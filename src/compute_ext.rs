use std::ffi::c_void;
use gl33::{GLenum, GLbitfield};

pub const GL_COMPUTE_SHADER: GLenum = GLenum(0x91B9);
pub const GL_SHADER_STORAGE_BUFFER: GLenum = GLenum(0x90D2);
pub const GL_SHADER_STORAGE_BARRIER_BIT: GLbitfield = GLbitfield(0x2000);
pub const GL_ALL_BARRIER_BITS: GLbitfield = GLbitfield(0xFFFFFFFF);
pub const GL_READ_WRITE: GLenum = GLenum(0x88BA);
pub const GL_RGBA32F: GLenum = GLenum(0x8814);

type DispatchComputeFn = unsafe extern "system" fn(u32, u32, u32);
type MemoryBarrierFn = unsafe extern "system" fn(GLbitfield);
type BindImageTextureFn = unsafe extern "system" fn(
  u32, u32, i32, u8, i32, GLenum, GLenum,
);

pub struct ComputeExt {
  pub dispatch_compute: DispatchComputeFn,
  pub memory_barrier: MemoryBarrierFn,
  pub bind_image_texture: BindImageTextureFn,
}

impl ComputeExt {
  pub fn dispatch_barrier(&self, x: u32, y: u32, z: u32) {
    unsafe {
      (self.dispatch_compute)(x, y, z);
      (self.memory_barrier)(GL_SHADER_STORAGE_BARRIER_BIT);
    }
  }
  pub unsafe fn load(get_proc: impl Fn(&str) -> *const c_void) -> Self {
    // Helper to load and verify the pointer isn't null
    let load_ptr = |name: &str| {
        let ptr = get_proc(name);
        assert!(!ptr.is_null(), "Failed to load OpenGL function: {}", name);
        ptr
    };

    unsafe {
      Self {
        // Note the added \0 at the end of each string
        dispatch_compute: std::mem::transmute(load_ptr("glDispatchCompute\0")),
        memory_barrier: std::mem::transmute(load_ptr("glMemoryBarrier\0")),
        bind_image_texture: std::mem::transmute(load_ptr("glBindImageTexture\0")),
      }
    } 
  }
}