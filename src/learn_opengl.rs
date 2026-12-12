use gl33::*;
use gl33::global_loader::*;
use std::os::raw::c_void;
use std::ffi::CString;
use std::fs;

use crate::compute_ext::{ComputeExt, GL_COMPUTE_SHADER};


pub const SCREEN_VS: &str = "assets/shaders/screen_uv.vs";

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
  /// Reads both files and builds the program; panics with the file name on failure.
  pub fn from_files(vert_path: &str, frag_path: &str) -> Self {
    let read = |p: &str| fs::read_to_string(p)
      .unwrap_or_else(|e| panic!("Failed to read {p}: {e}"));
    Self::from_vert_frag(&read(vert_path), &read(frag_path))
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
  /// Makes a new shader.
  ///
  /// Prefer the [`Shader::from_source`](Shader::from_source) method.
  ///
  /// Possibly skip the direct creation of the shader object and use
  /// [`ShaderProgram::from_vert_frag`](ShaderProgram::from_vert_frag).
  pub fn new(ty: ShaderType) -> Option<Self> {
    let shader = unsafe { glCreateShader(ty.gl()) };
    if shader != 0 {
      Some(Self(shader))
    } else {
      None
    }
  }

  /// Assigns a source string to the shader.
  ///
  /// Replaces any previously assigned source.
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

  /// Compiles the shader based on the current source.
  pub fn compile(&self) {
    unsafe { glCompileShader(self.0) };
  }

  /// Checks if the last compile was successful or not.
  pub fn compile_success(&self) -> bool {
    let mut compiled = 0;
    unsafe { glGetShaderiv(self.0, GL_COMPILE_STATUS, &mut compiled) };
    compiled == GL_TRUE.0 as i32
  }

  /// Gets the info log for the shader.
  ///
  /// Usually you use this to get the compilation log when a compile failed.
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

  /// Marks a shader for deletion.
  ///
  /// Note: This _does not_ immediately delete the shader. It only marks it for
  /// deletion. If the shader has been previously attached to a program then the
  /// shader will stay allocated until it's unattached from that program.
  pub fn delete(self) {
    unsafe { glDeleteShader(self.0) };
  }

  /// Takes a shader type and source string and produces either the compiled
  /// shader or an error message.
  ///
  /// Prefer [`ShaderProgram::from_vert_frag`](ShaderProgram::from_vert_frag),
  /// it makes a complete program from the vertex and fragment sources all at
  /// once.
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
  /// Allocates a new program object.
  ///
  /// Prefer [`ShaderProgram::from_vert_frag`](ShaderProgram::from_vert_frag),
  /// it makes a complete program from the vertex and fragment sources all at
  /// once.
  pub fn new() -> Option<Self> {
    let prog = unsafe { glCreateProgram() };
    if prog != 0 {
      Some(Self(prog))
    } else {
      None
    }
  }

  /// Attaches a shader object to this program object.
  pub fn attach_shader(&self, shader: &Shader) {
    unsafe { glAttachShader(self.0, shader.0) };
  }

  /// Links the various attached, compiled shader objects into a usable program.
  pub fn link_program(&self) {
    unsafe { glLinkProgram(self.0) };
  }

  /// Checks if the last linking operation was successful.
  pub fn link_success(&self) -> bool {
    let mut success = 0;
    unsafe { glGetProgramiv(self.0, GL_LINK_STATUS, &mut success) };
    success == GL_TRUE.0 as i32
  }

  /// Gets the log data for this program.
  ///
  /// This is usually used to check the message when a program failed to link.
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

  /// Sets the program as the program to use when drawing.
  pub fn use_program(&self) {
    unsafe { glUseProgram(self.0) };
  }

  /// Marks the program for deletion.
  ///
  /// Note: This _does not_ immediately delete the program. If the program is
  /// currently in use it won't be deleted until it's not the active program.
  /// When a program is finally deleted and attached shaders are unattached.
  pub fn delete(self) {
    unsafe { glDeleteProgram(self.0) };
  }

  /// Takes a vertex shader source string and a fragment shader source string
  /// and either gets you a working program object or gets you an error message.
  ///
  /// This is the preferred way to create a simple shader program in the common
  /// case. It's just less error prone than doing all the steps yourself.
  pub fn from_vert_frag(vert: &str, frag: &str) -> Result<Self, String> {
    let p =
      Self::new().ok_or_else(|| "Couldn't allocate a program".to_string())?;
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
  /// Just show the points.
  Point,
  /// Just show the lines.
  Line,
  /// Fill in the polygons.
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
        raw_data.as_ptr() as *const c_void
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