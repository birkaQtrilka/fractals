use gl33::*;
use gl33::global_loader::*;
use std::ffi::{CStr, CString};
use std::fs;
use std::os::raw::c_void;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::compute_ext::{ComputeExt, GL_COMPUTE_SHADER};

pub const SCREEN_VS: &str = "assets/shaders/screen_uv.vs";

// OpenGL 4.1 / ARB_get_program_binary constants (not exposed by gl33)
const GL_PROGRAM_BINARY_RETRIEVABLE_HINT: u32 = 0x8257;
const GL_PROGRAM_BINARY_LENGTH: GLenum = GLenum(0x8741);
const GL_NUM_PROGRAM_BINARY_FORMATS: GLenum = GLenum(0x87FE);
const CACHE_MAGIC: &[u8; 4] = b"GLPB";

#[derive(Clone, Copy)]
struct ProgramBinaryFns {
  program_parameteri: unsafe extern "system" fn(u32, u32, i32),
  get_program_binary: unsafe extern "system" fn(u32, i32, *mut i32, *mut u32, *mut c_void),
  program_binary: unsafe extern "system" fn(u32, u32, *const c_void, i32),
}

static PROGRAM_BINARY_FNS: OnceLock<Option<ProgramBinaryFns>> = OnceLock::new();

fn is_valid_proc_ptr(ptr: *const c_void) -> bool {
  let addr = ptr as usize;
  addr > 3 && addr != usize::MAX
}

unsafe fn load_program_binary_fns_with(
  mut get_proc: impl FnMut(*const u8) -> *const c_void,
) -> Option<ProgramBinaryFns> {
  let p_param = get_proc(b"glProgramParameteri\0".as_ptr());
  let p_get = get_proc(b"glGetProgramBinary\0".as_ptr());
  let p_bin = get_proc(b"glProgramBinary\0".as_ptr());
unsafe {

  if is_valid_proc_ptr(p_param) && is_valid_proc_ptr(p_get) && is_valid_proc_ptr(p_bin) {
    Some(ProgramBinaryFns {
      program_parameteri: std::mem::transmute(p_param),
      get_program_binary: std::mem::transmute(p_get),
      program_binary: std::mem::transmute(p_bin),
    })
  } else {
    None
  }
}
}

#[cfg(target_os = "windows")]
#[link(name = "opengl32")]
unsafe extern "system" {
  fn wglGetProcAddress(lpszProc: *const i8) -> *const c_void;
}

fn program_binary_fns() -> Option<ProgramBinaryFns> {
  *PROGRAM_BINARY_FNS.get_or_init(|| {
    #[cfg(target_os = "windows")]
    unsafe {
      load_program_binary_fns_with(|name| wglGetProcAddress(name.cast()))
    }
    #[cfg(not(target_os = "windows"))]
    {
      None
    }
  })
}

fn num_binary_formats() -> i32 {
  let mut count = 0;
  unsafe { glGetIntegerv(GL_NUM_PROGRAM_BINARY_FORMATS, &mut count) };
  count
}

unsafe fn gl_string_bytes(name: GLenum) -> &'static [u8] {
  let ptr = glGetString(name);
  if ptr.is_null() {
    b""
  } else {
    CStr::from_ptr(ptr.cast()).to_bytes()
  }
}

fn shader_cache_path(vert: &str, frag: &str, cache_tag: Option<&str>) -> PathBuf {
  let renderer = unsafe { gl_string_bytes(GL_RENDERER) };
  let version = unsafe { gl_string_bytes(GL_VERSION) };

  // Deterministic 64-bit FNV-1a hash over sources + GL_RENDERER + GL_VERSION
  let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
  let mut feed = |bytes: &[u8]| {
    for &b in bytes {
      hash ^= b as u64;
      hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash ^= 0xff;
    hash = hash.wrapping_mul(0x0100_0000_01b3);
  };

  feed(vert.as_bytes());
  feed(frag.as_bytes());
  feed(renderer);
  feed(version);

  let tag = cache_tag.unwrap_or("shader");
  PathBuf::from(format!("cache/{tag}_{hash:016x}.bin"))
}

pub trait GlProgram {
  fn id(&self) -> u32;

  fn bind(&self) { unsafe { glUseProgram(self.id()) } }

  fn loc(&self, name: &str) -> i32 {
    let c = CString::new(name).expect("uniform name contains NUL");
    unsafe { glGetUniformLocation(self.id(), c.as_ptr().cast()) }
  }

  // The setters bind the program first, so they're safe to call at any time.
  fn set_i32(&self, name: &str, v: i32)  { self.bind(); unsafe { glUniform1i(self.loc(name), v) } }
  fn set_u32(&self, name: &str, v: u32)  { self.bind(); unsafe { glUniform1ui(self.loc(name), v) } }
  fn set_f32(&self, name: &str, v: f32)  { self.bind(); unsafe { glUniform1f(self.loc(name), v) } }
  fn set_vec2(&self, name: &str, x: f32, y: f32) { self.bind(); unsafe { glUniform2f(self.loc(name), x, y) } }
  fn set_vec2_i32(&self, name: &str, x: i32, y: i32) {
    self.bind(); unsafe { glUniform2i(self.loc(name), x, y) }
  }
  fn set_vec4(&self, name: &str, x: f32, y: f32, z: f32, w: f32) {
    self.bind(); unsafe { glUniform4f(self.loc(name), x, y, z, w) }
  }
  fn set_vec3(&self, name: &str, x: f32, y: f32, z: f32) { self.bind(); unsafe { glUniform3f(self.loc(name), x, y, z) } }
}
impl GlProgram for ShaderProgram  { fn id(&self) -> u32 { self.0 } }
impl GlProgram for ComputeProgram { fn id(&self) -> u32 { self.0 } }

impl ShaderProgram {
  /// Optional cross-platform initializer (e.g. on Linux/macOS) using the same
  /// `get_proc_address` closure passed to `gl33::global_loader::load_global_gl`.
  /// On Windows this is loaded automatically via `wglGetProcAddress`.
  pub unsafe fn init_program_binary(get_proc: impl FnMut(*const u8) -> *const c_void) {
    let fns = load_program_binary_fns_with(get_proc);
    let _ = PROGRAM_BINARY_FNS.set(fns);
  }

  /// Reads both files and builds the program; panics with the file name on failure.
  pub fn from_files(vert_path: &str, frag_path: &str) -> Self {
    let read = |p: &str| fs::read_to_string(p)
      .unwrap_or_else(|e| panic!("Failed to read {p}: {e}"));
    let cache_tag = Path::new(frag_path)
      .file_stem()
      .and_then(|s| s.to_str());
    Self::from_vert_frag_cached(&read(vert_path), &read(frag_path), cache_tag)
      .unwrap_or_else(|e| panic!("{frag_path}: {e}"))
  }

  /// Fullscreen-triangle program with the shared vertex shader.
  pub fn fullscreen(frag_path: &str) -> Self {
    Self::from_files(SCREEN_VS, frag_path)
  }
}

/// Allocates an empty 2D texture with the given filter and wrap mode.
pub fn create_texture_2d(
  width: i32, height: i32,
  internal_format: GLenum, format: GLenum, ty: GLenum,
  filter: GLenum, wrap: GLenum,
) -> u32 {
  let mut id = 0;
  unsafe {
    glGenTextures(1, &mut id);
    glBindTexture(GL_TEXTURE_2D, id);
    for (pname, value) in [
      (GL_TEXTURE_MIN_FILTER, filter), (GL_TEXTURE_MAG_FILTER, filter),
      (GL_TEXTURE_WRAP_S, wrap),       (GL_TEXTURE_WRAP_T, wrap),
    ] {
      glTexParameteri(GL_TEXTURE_2D, pname, value.0 as i32);
    }
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    glTexImage2D(GL_TEXTURE_2D, 0, internal_format.0 as i32, width, height, 0,
                 format, ty, std::ptr::null());
  }
  id
}

/// Creates a cubic `GL_R8` 3D texture from `size * size * size` bytes.
pub fn create_texture_3d_r8(size: i32, filter: GLenum, wrap: GLenum, data: &[u8]) -> u32 {
  assert_eq!(
    data.len(),
    (size * size * size) as usize,
    "3D texture data length must match size^3"
  );
  let mut id = 0;
  unsafe {
    glGenTextures(1, &mut id);
    glBindTexture(GL_TEXTURE_3D, id);
    for (pname, value) in [
      (GL_TEXTURE_MIN_FILTER, filter),
      (GL_TEXTURE_MAG_FILTER, filter),
      (GL_TEXTURE_WRAP_S, wrap),
      (GL_TEXTURE_WRAP_T, wrap),
      (GL_TEXTURE_WRAP_R, wrap),
    ] {
      glTexParameteri(GL_TEXTURE_3D, pname, value.0 as i32);
    }
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    glTexImage3D(
      GL_TEXTURE_3D,
      0,
      GL_R8.0 as i32,
      size,
      size,
      size,
      0,
      GL_RED,
      GL_UNSIGNED_BYTE,
      data.as_ptr().cast(),
    );
    glBindTexture(GL_TEXTURE_3D, 0);
  }
  id
}

/// Uploads a full-texture update (no reallocation).
pub fn update_texture_2d<T>(id: u32, width: i32, height: i32, format: GLenum, ty: GLenum, data: &[T]) {
  debug_assert!(data.len() >= (width * height) as usize, "texture data too small");
  unsafe {
    glBindTexture(GL_TEXTURE_2D, id);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    glTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, width, height, format, ty, data.as_ptr().cast());
  }
}

/// Sets the color to clear to when clearing the screen.
pub fn clear_color(r: f32, g: f32, b: f32, a: f32) {
  unsafe { glClearColor(r, g, b, a) }
}

/// Basic wrapper for a VAO or [Vertex Array
/// Object](https://www.khronos.org/opengl/wiki/Vertex_Specification#Vertex_Array_Object).
pub struct VertexArray(pub u32);
impl VertexArray {
  /// Creates a new vertex array object
  pub fn new() -> Option<Self> {
    let mut vao = 0;
    unsafe { glGenVertexArrays(1, &mut vao) };
    if vao != 0 {
      Some(Self(vao))
    } else {
      None
    }
  }

  /// Bind this vertex array as the current vertex array object
  pub fn bind(&self) {
    unsafe { glBindVertexArray(self.0) }
  }

  /// Clear the current vertex array object binding.
  pub fn clear_binding() {
    unsafe { glBindVertexArray(0) }
  }
}

/// The types of buffer object that you can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferType {
  /// Array Buffers holds arrays of vertex data for drawing.
  Array,
  /// Element Array Buffers hold indexes of what vertexes to use for drawing.
  ElementArray,
}
impl BufferType {
  fn gl(self) -> GLenum {
    match self {
      BufferType::Array => GL_ARRAY_BUFFER,
      BufferType::ElementArray => GL_ELEMENT_ARRAY_BUFFER,
    }
  }
}

/// Basic wrapper for a [Buffer
/// Object](https://www.khronos.org/opengl/wiki/Buffer_Object).
pub struct Buffer(pub u32);
impl Buffer {
  /// Makes a new vertex buffer
  pub fn new() -> Option<Self> {
    let mut vbo = 0;
    unsafe {
      glGenBuffers(1, &mut vbo);
    }
    if vbo != 0 {
      Some(Self(vbo))
    } else {
      None
    }
  }

  /// Bind this vertex buffer for the given type
  pub fn bind(&self, ty: BufferType) {
    unsafe { glBindBuffer(ty.gl(), self.0) }
  }

  /// Clear the current vertex buffer binding for the given type.
  pub fn clear_binding(ty: BufferType) {
    unsafe { glBindBuffer(ty.gl(), 0) }
  }
}

/// Places a slice of data into a previously-bound buffer.
pub fn buffer_data(ty: BufferType, data: &[u8], usage: GLenum) {
  unsafe {
    glBufferData(
      ty.gl(),
      data.len().try_into().unwrap(),
      data.as_ptr().cast(),
      usage,
    );
  }
}

/// The types of shader object.
pub enum ShaderType { Vertex, Fragment, Compute }
impl ShaderType {
  fn gl(self) -> gl33::ShaderType {
    match self {
      ShaderType::Vertex => GL_VERTEX_SHADER,
      ShaderType::Fragment => GL_FRAGMENT_SHADER,
      ShaderType::Compute => GL_COMPUTE_SHADER,
    }
  }
}

/// A handle to a [Shader
/// Object](https://www.khronos.org/opengl/wiki/GLSL_Object#Shader_objects)
pub struct Shader(pub u32);

impl Shader {
  pub fn new(ty: ShaderType) -> Option<Self> {
    let shader = unsafe { glCreateShader(ty.gl()) };
    if shader != 0 {
      Some(Self(shader))
    } else {
      None
    }
  }

  pub fn set_source(&self, src: &str) {
    unsafe {
      glShaderSource(
        self.0,
        1,
        &(src.as_bytes().as_ptr().cast()),
        &(src.len().try_into().unwrap()),
      );
    }
  }

  pub fn compile(&self) {
    unsafe { glCompileShader(self.0) };
  }

  pub fn compile_success(&self) -> bool {
    let mut compiled = 0;
    unsafe { glGetShaderiv(self.0, GL_COMPILE_STATUS, &mut compiled) };
    compiled == GL_TRUE.0 as i32
  }

  pub fn info_log(&self) -> String {
    let mut needed_len = 0;
    unsafe { glGetShaderiv(self.0, GL_INFO_LOG_LENGTH, &mut needed_len) };
    let mut v: Vec<u8> = Vec::with_capacity(needed_len.try_into().unwrap());
    let mut len_written = 0_i32;
    unsafe {
      glGetShaderInfoLog(
        self.0,
        v.capacity().try_into().unwrap(),
        &mut len_written,
        v.as_mut_ptr().cast(),
      );
      v.set_len(len_written.try_into().unwrap());
    }
    String::from_utf8_lossy(&v).into_owned()
  }

  pub fn delete(self) {
    unsafe { glDeleteShader(self.0) };
  }

  pub fn from_source(ty: ShaderType, source: &str) -> Result<Self, String> {
    let id = Self::new(ty)
      .ok_or_else(|| "Couldn't allocate new shader".to_string())?;
    id.set_source(source);
    id.compile();
    if id.compile_success() {
      Ok(id)
    } else {
      let out = id.info_log();
      id.delete();
      Err(out)
    }
  }
}

/// A handle to a [Program
/// Object](https://www.khronos.org/opengl/wiki/GLSL_Object#Program_objects)
pub struct ShaderProgram(pub u32);
impl ShaderProgram {
  pub fn new() -> Option<Self> {
    let prog = unsafe { glCreateProgram() };
    if prog != 0 {
      Some(Self(prog))
    } else {
      None
    }
  }

  pub fn attach_shader(&self, shader: &Shader) {
    unsafe { glAttachShader(self.0, shader.0) };
  }

  pub fn link_program(&self) {
    unsafe { glLinkProgram(self.0) };
  }

  pub fn link_success(&self) -> bool {
    let mut success = 0;
    unsafe { glGetProgramiv(self.0, GL_LINK_STATUS, &mut success) };
    success == GL_TRUE.0 as i32
  }

  pub fn info_log(&self) -> String {
    let mut needed_len = 0;
    unsafe { glGetProgramiv(self.0, GL_INFO_LOG_LENGTH, &mut needed_len) };
    let mut v: Vec<u8> = Vec::with_capacity(needed_len.try_into().unwrap());
    let mut len_written = 0_i32;
    unsafe {
      glGetProgramInfoLog(
        self.0,
        v.capacity().try_into().unwrap(),
        &mut len_written,
        v.as_mut_ptr().cast(),
      );
      v.set_len(len_written.try_into().unwrap());
    }
    String::from_utf8_lossy(&v).into_owned()
  }

  pub fn use_program(&self) {
    unsafe { glUseProgram(self.0) };
  }

  pub fn delete(self) {
    unsafe { glDeleteProgram(self.0) };
  }

  fn try_load_cached(cache_path: &Path, fns: ProgramBinaryFns) -> Option<Self> {
    let bytes = fs::read(cache_path).ok()?;
    if bytes.len() < 12 || &bytes[0..4] != CACHE_MAGIC {
      return None;
    }
    let format = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let data_len = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    if bytes.len() != 12 + data_len {
      return None;
    }

    let p = Self::new()?;
    unsafe {
      (fns.program_binary)(p.0, format, bytes[12..].as_ptr().cast(), data_len as i32);
    }
    if p.link_success() {
      Some(p)
    } else {
      p.delete();
      None
    }
  }

  fn save_cached(&self, cache_path: &Path, fns: ProgramBinaryFns) {
    let mut bin_len: i32 = 0;
    unsafe { glGetProgramiv(self.0, GL_PROGRAM_BINARY_LENGTH, &mut bin_len) };
    if bin_len <= 0 {
      return;
    }

    let mut buf = vec![0u8; bin_len as usize];
    let mut written: i32 = 0;
    let mut format: u32 = 0;
    unsafe {
      (fns.get_program_binary)(
        self.0,
        bin_len,
        &mut written,
        &mut format,
        buf.as_mut_ptr().cast(),
      );
    }
    if written <= 0 {
      return;
    }
    let written = written as usize;
    if let Some(parent) = cache_path.parent() {
      let _ = fs::create_dir_all(parent);
    }

    let mut out = Vec::with_capacity(12 + written);
    out.extend_from_slice(CACHE_MAGIC);
    out.extend_from_slice(&format.to_le_bytes());
    out.extend_from_slice(&(written as u32).to_le_bytes());
    out.extend_from_slice(&buf[..written]);
    let _ = fs::write(cache_path, &out);
  }

  pub fn from_vert_frag(vert: &str, frag: &str) -> Result<Self, String> {
    Self::from_vert_frag_cached(vert, frag, None)
  }

  pub fn from_vert_frag_cached(
    vert: &str,
    frag: &str,
    cache_tag: Option<&str>,
  ) -> Result<Self, String> {
    let can_cache = program_binary_fns().filter(|_| num_binary_formats() > 0);
    let cache_path = can_cache.map(|_| shader_cache_path(vert, frag, cache_tag));

    if let (Some(fns), Some(path)) = (can_cache, cache_path.as_deref()) {
      if let Some(cached) = Self::try_load_cached(path, fns) {
        return Ok(cached);
      }
    }

    let p =
      Self::new().ok_or_else(|| "Couldn't allocate a program".to_string())?;
    if let Some(fns) = can_cache {
      unsafe {
        (fns.program_parameteri)(p.0, GL_PROGRAM_BINARY_RETRIEVABLE_HINT, GL_TRUE.0 as i32);
      }
    }

    let v = Shader::from_source(ShaderType::Vertex, vert)
      .map_err(|e| format!("Vertex Compile Error: {}", e))?;
    let f = Shader::from_source(ShaderType::Fragment, frag)
      .map_err(|e| format!("Fragment Compile Error: {}", e))?;
    p.attach_shader(&v);
    p.attach_shader(&f);
    p.link_program();
    v.delete();
    f.delete();

    if p.link_success() {
      if let (Some(fns), Some(path)) = (can_cache, cache_path.as_deref()) {
        p.save_cached(path, fns);
      }
      Ok(p)
    } else {
      let out = format!("Program Link Error: {}", p.info_log());
      p.delete();
      Err(out)
    }
  }
}

/// The polygon display modes you can set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolygonMode {
  Point,
  Line,
  Fill,
}
impl PolygonMode {
  fn gl(self) -> GLenum {
    match self {
      PolygonMode::Point => GL_POINT,
      PolygonMode::Line => GL_LINE,
      PolygonMode::Fill => GL_FILL,
    }
  }
}

/// Sets the font and back polygon mode to the mode given.
pub fn polygon_mode(mode: PolygonMode) {
  unsafe { glPolygonMode(GL_FRONT_AND_BACK, mode.gl()) };
}

pub fn create_gl_texture_from_img(file_path: &str) -> u32 {
  let img = image::open(file_path).expect("Failed to load texture file");

  let img = img.flipv();
  let rgba = img.into_rgba8();
  let (width, height) = rgba.dimensions();
  let raw_data = rgba.as_raw();
  unsafe {
    let mut texture_id: u32 = 0;
    glGenTextures(1, &mut texture_id);

    glBindTexture(GL_TEXTURE_2D, texture_id);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT.0 as i32);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT.0 as i32);

    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR.0 as i32);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR.0 as i32);

    glTexImage2D(
      GL_TEXTURE_2D,
      0,
      GL_RGBA8.0 as i32,
      width as i32,
      height as i32,
      0,
      GL_RGBA,
      GL_UNSIGNED_BYTE,
      raw_data.as_ptr() as *const c_void,
    );
    glGenerateMipmap(GL_TEXTURE_2D);
    glBindTexture(GL_TEXTURE_2D, 0);
    texture_id
  }
}

pub fn create_gl_texture_from_bytes(width: u32, height: u32, data: &[u8]) -> u32 {
  assert_eq!(
    data.len(),
    (width * height * 4) as usize,
    "Data length does not match width * height * 4"
  );
  unsafe {
    let mut texture_id: u32 = 0;
    glGenTextures(1, &mut texture_id);
    glBindTexture(GL_TEXTURE_2D, texture_id);

    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT.0 as i32);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT.0 as i32);

    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST.0 as i32);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST.0 as i32);

    glTexImage2D(
      GL_TEXTURE_2D,
      0,
      GL_RGBA8.0 as i32,
      width as i32,
      height as i32,
      0,
      GL_RGBA,
      GL_UNSIGNED_BYTE,
      data.as_ptr() as *const c_void,
    );

    glGenerateMipmap(GL_TEXTURE_2D);

    glBindTexture(GL_TEXTURE_2D, 0);

    texture_id
  }
}

/// A handy helper that generates a texture using a function/closure for each pixel.
pub fn generate_texture<F>(width: u32, height: u32, mut pixel_color_func: F) -> Vec<u8>
where
  F: FnMut(u32, u32) -> [u8; 4],
{
  let mut pixel_data = Vec::with_capacity((width * height * 4) as usize);

  for y in 0..height {
    for x in 0..width {
      let rgba = pixel_color_func(x, y);
      pixel_data.extend_from_slice(&rgba);
    }
  }
  pixel_data
}

pub struct ComputeProgram(pub u32);

impl ComputeProgram {
  pub fn from_source(src: &str) -> Result<Self, String> {
    let shader = Shader::from_source(ShaderType::Compute, src)?;
    let prog = ShaderProgram::new().ok_or("Couldn't allocate program")?;
    prog.attach_shader(&shader);
    prog.link_program();
    shader.delete();
    if prog.link_success() {
      Ok(Self(prog.0))
    } else {
      Err(prog.info_log())
    }
  }

  pub fn dispatch(&self, ext: &ComputeExt, x: u32, y: u32, z: u32) {
    unsafe {
      glUseProgram(self.0);
      (ext.dispatch_compute)(x, y, z);
    }
  }
}