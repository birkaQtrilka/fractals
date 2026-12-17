//! Rasterises the .obj scene objects into a G-buffer. The disco raymarcher then reads it:
//!   * `depth`    -> where haze stops, and what occludes the ball
//!   * `albedo`   -> rgb albedo, a = metallic
//!   * `normal`   -> xyz world normal (normal map applied), a = roughness
//!   * `emissive` -> rgb emissive
//! Texture units used when sampling from the disco shader:
//!   2 = depth, 3 = albedo, 4 = normal, 5 = emissive  (0 = noise, 1 = haze).
use gl33::global_loader::*;
use gl33::*;

use super::math::{self, Mat4};
use super::material::Material;
use super::object::SceneObject;
use super::texture::texture_unit;
use crate::learn_opengl::{create_texture_2d, GlProgram, ShaderProgram};

pub const GEOMETRY_VS: &str = "assets/shaders/disco/geometry.vs";
pub const GEOMETRY_FS: &str = "assets/shaders/disco/geometry.fs";

pub const UNIT_DEPTH: u32 = 2;
pub const UNIT_ALBEDO: u32 = 3;
pub const UNIT_NORMAL: u32 = 4;
pub const UNIT_EMISSIVE: u32 = 5;

pub struct GBuffer {
  fbo: u32,
  albedo: u32,
  normal: u32,
  emissive: u32,
  depth: u32,
  pub w: i32,
  pub h: i32,
}

impl GBuffer {
  fn new(w: i32, h: i32) -> Self {
    let (w, h) = (w.max(1), h.max(1));
    let mut prev_tex = 0;
    let mut prev_fbo = 0;
    unsafe {
      glGetIntegerv(GL_TEXTURE_BINDING_2D, &mut prev_tex);
      glGetIntegerv(GL_FRAMEBUFFER_BINDING, &mut prev_fbo);
    }
    let color = || create_texture_2d(w, h, GL_RGBA16F, GL_RGBA, GL_FLOAT, GL_NEAREST, GL_CLAMP_TO_EDGE);
    let albedo = color();
    let normal = color();
    let emissive = color();
    let depth = create_texture_2d(
      w, h, GL_DEPTH_COMPONENT32F, GL_DEPTH_COMPONENT, GL_FLOAT, GL_NEAREST, GL_CLAMP_TO_EDGE,
    );

    let mut fbo = 0;
    unsafe {
      glBindTexture(GL_TEXTURE_2D, prev_tex as u32);
      glGenFramebuffers(1, &mut fbo);
      glBindFramebuffer(GL_FRAMEBUFFER, fbo);
      glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, albedo, 0);
      glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT1, GL_TEXTURE_2D, normal, 0);
      glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT2, GL_TEXTURE_2D, emissive, 0);
      glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_TEXTURE_2D, depth, 0);
      // If the compiler complains about the type here, wrap as DrawBufferMode(GL_COLOR_ATTACHMENT0.0) etc.
      let bufs = [GL_COLOR_ATTACHMENT0, GL_COLOR_ATTACHMENT1, GL_COLOR_ATTACHMENT2];
      glDrawBuffers(3, bufs.as_ptr());
      assert_eq!(
        glCheckFramebufferStatus(GL_FRAMEBUFFER).0,
        GL_FRAMEBUFFER_COMPLETE.0,
        "geometry G-buffer incomplete"
      );
      glBindFramebuffer(GL_FRAMEBUFFER, prev_fbo as u32);
    }
    Self { fbo, albedo, normal, emissive, depth, w, h }
  }

  fn destroy(&self) {
    unsafe {
      glDeleteFramebuffers(1, &self.fbo);
      glDeleteTextures(1, &self.albedo);
      glDeleteTextures(1, &self.normal);
      glDeleteTextures(1, &self.emissive);
      glDeleteTextures(1, &self.depth);
    }
  }

  fn bind_unit(unit: u32, tex: u32) {
    unsafe {
      glActiveTexture(texture_unit(unit));
      glBindTexture(GL_TEXTURE_2D, tex);
    }
  }

  /// Volume pass only needs depth.
  pub fn bind_depth(&self) {
    Self::bind_unit(UNIT_DEPTH, self.depth);
  }

  /// Composite pass.
  pub fn bind_all(&self) {
    Self::bind_unit(UNIT_DEPTH, self.depth);
    Self::bind_unit(UNIT_ALBEDO, self.albedo);
    Self::bind_unit(UNIT_NORMAL, self.normal);
    Self::bind_unit(UNIT_EMISSIVE, self.emissive);
  }
}

struct GeoUniforms {
  model: i32,
  view_proj: i32,
  cam_pos: i32,
  albedo: i32,
  metallic: i32,
  roughness: i32,
  emissive: i32,
  uv_scale: i32,
}

pub struct GeometryPass {
  program: ShaderProgram,
  u: GeoUniforms,
  pub gbuffer: GBuffer,
  pub near: f32,
  pub far: f32,
}

impl GeometryPass {
  pub fn new(viewport: &[i32; 4]) -> Self {
    let program = ShaderProgram::from_files(GEOMETRY_VS, GEOMETRY_FS);
    program.set_i32("albedo_tex", 0);
    program.set_i32("normal_tex", 1);
    program.set_i32("emissive_tex", 2);
    let u = GeoUniforms {
      model: program.loc("model"),
      view_proj: program.loc("view_proj"),
      cam_pos: program.loc("cam_pos"),
      albedo: program.loc("albedo"),
      metallic: program.loc("metallic"),
      roughness: program.loc("roughness"),
      emissive: program.loc("emissive"),
      uv_scale: program.loc("uv_scale"),
    };
    Self {
      program,
      u,
      gbuffer: GBuffer::new(viewport[2], viewport[3]),
      near: 0.05,
      far: 100.0,
    }
  }

  fn ensure_size(&mut self, w: i32, h: i32) {
    if (w.max(1), h.max(1)) != (self.gbuffer.w, self.gbuffer.h) {
      self.gbuffer.destroy();
      self.gbuffer = GBuffer::new(w, h);
    }
  }

  fn apply_material(&self, m: &Material) {
    m.albedo_tex.bind(0);
    m.normal_tex.bind(1);
    m.emissive_tex.bind(2);
    unsafe {
      glUniform3f(self.u.albedo, m.albedo[0], m.albedo[1], m.albedo[2]);
      glUniform1f(self.u.metallic, m.metallic);
      glUniform1f(self.u.roughness, m.roughness);
      glUniform3f(self.u.emissive, m.emissive[0], m.emissive[1], m.emissive[2]);
      glUniform2f(self.u.uv_scale, m.uv_scale[0], m.uv_scale[1]);
    }
  }

  /// Renders all visible objects. The camera parameters must be the ones the raymarcher
  /// uses (same position / target / vertical fov), otherwise the depth will not line up.
  /// Restores framebuffer, viewport, clear colour and depth/cull/blend state.
  pub fn render(
    &mut self,
    vp: [i32; 4],
    cam_pos: [f32; 3],
    cam_target: [f32; 3],
    fov_deg: f32,
    objects: &[SceneObject],
  ) {
    self.ensure_size(vp[2], vp[3]);
    let view = math::look_at(cam_pos, cam_target, [0.0, 1.0, 0.0]);
    let proj = math::perspective(fov_deg, vp[2] as f32 / vp[3].max(1) as f32, self.near, self.far);
    let view_proj: Mat4 = math::mul(&proj, &view);

    let (mut prev_fbo, mut prev_vao, mut depth_test, mut cull, mut blend) =
      (0, 0, 0, 0, 0);
    let mut clear = [0.0f32; 4];
    unsafe {
      glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &mut prev_fbo);
      glGetIntegerv(GL_VERTEX_ARRAY_BINDING, &mut prev_vao);
      glGetIntegerv(GL_DEPTH_TEST, &mut depth_test);
      glGetIntegerv(GL_CULL_FACE, &mut cull);
      glGetIntegerv(GL_BLEND, &mut blend);
      glGetFloatv(GL_COLOR_CLEAR_VALUE, clear.as_mut_ptr());

      glBindFramebuffer(GL_FRAMEBUFFER, self.gbuffer.fbo);
      glViewport(0, 0, self.gbuffer.w, self.gbuffer.h);
      glDisable(GL_BLEND);
      glDisable(GL_CULL_FACE); // imported rooms are often single-sided with arbitrary winding
      glEnable(GL_DEPTH_TEST);
      glDepthMask(1);
      glClearColor(0.0, 0.0, 0.0, 0.0);
      glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    }

    self.program.use_program();
    unsafe {
      glUniformMatrix4fv(self.u.view_proj, 1, 0, view_proj.as_ptr());
      glUniform3f(self.u.cam_pos, cam_pos[0], cam_pos[1], cam_pos[2]);
    }
    for obj in objects.iter().filter(|o| o.visible) {
      let model_m = obj.transform.matrix();
      unsafe { glUniformMatrix4fv(self.u.model, 1, 0, model_m.as_ptr()) };
      let mesh = &obj.model.mesh;
      mesh.bind();
      for (sm, mat) in mesh.submeshes.iter().zip(obj.model.materials.iter()) {
        self.apply_material(mat);
        mesh.draw_submesh(sm);
      }
    }

    unsafe {
      glBindVertexArray(prev_vao as u32);
      glActiveTexture(GL_TEXTURE0);
      glBindFramebuffer(GL_FRAMEBUFFER, prev_fbo as u32);
      glViewport(vp[0], vp[1], vp[2], vp[3]);
      glClearColor(clear[0], clear[1], clear[2], clear[3]);
      if depth_test == 0 { glDisable(GL_DEPTH_TEST); }
      if cull != 0 { glEnable(GL_CULL_FACE); }
      if blend != 0 { glEnable(GL_BLEND); }
    }
  }
}
