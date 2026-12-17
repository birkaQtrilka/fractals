use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use gl33::global_loader::*;
use gl33::*;
use serde::{Deserialize, Serialize};

use crate::disco::disco_lights::DiscoLightAnimator;
use crate::learn_opengl::{
  create_texture_2d, create_texture_3d_r8, GlProgram, ShaderProgram, SCREEN_VS,
};
use crate::program::Updater;
use crate::scene3d::assets::AssetManager;
use crate::scene3d::geometry_pass::GeometryPass;
use crate::scene3d::object::{SceneDesc, SceneObject};
use crate::Context;

/// Must match MAX_LIGHTS in disco.fs.
const MAX_LIGHTS: usize = 8;
const NOISE_TEX_SIZE: usize = 32;
/// Lattice cells across the noise texture; matches `q * 0.125` in disco.fs.
const NOISE_PERIOD: i32 = 8;
const FRAG_PATH: &str = "assets/shaders/disco/disco.fs";
const LIGHTS_PATH: &str = "assets/disco_lights.json";
const LIGHTS_RELOAD_INTERVAL: Duration = Duration::from_millis(500);
const SCENE_PATH: &str = "assets/disco_scene.json";

fn normalize(v: [f32; 3]) -> [f32; 3] {
  let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
  [v[0] / l, v[1] / l, v[2] / l]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
  a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn xorshift32(s: &mut u32) -> u32 {
  let mut x = *s;
  x ^= x << 13;
  x ^= x >> 17;
  x ^= x << 5;
  *s = x;
  x
}

/// Uniform float in [0, 1).
fn rnd(s: &mut u32) -> f32 {
  (xorshift32(s) >> 8) as f32 / 16_777_216.0
}

/// Seamlessly tileable 3D gradient (Perlin) noise as a `size^3` byte buffer.
///
/// The gradient lattice itself is periodic (`period` cells per edge), so the result tiles
/// perfectly with ONE sample per texel (the old version blended 8 samples per texel, which
/// was ~8x slower and noticeably slow in debug builds). Samples are taken at texel centres,
/// which is exactly what the GPU's `GL_LINEAR` + `GL_REPEAT` lookup assumes.
fn generate_tileable_perlin_3d(size: usize, period: i32, seed: u32) -> Vec<u8> {
  let cells = (period * period * period) as usize;
  let mut rng = seed.wrapping_mul(2_654_435_761).wrapping_add(0x6D2B_79F5) | 1;

  let mut grads: Vec<[f32; 3]> = Vec::with_capacity(cells);
  for _ in 0..cells {
    let g = loop {
      let v = [
        rnd(&mut rng) * 2.0 - 1.0,
        rnd(&mut rng) * 2.0 - 1.0,
        rnd(&mut rng) * 2.0 - 1.0,
      ];
      let l2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
      if l2 > 1e-3 && l2 <= 1.0 {
        let inv = 1.0 / l2.sqrt();
        break [v[0] * inv, v[1] * inv, v[2] * inv];
      }
    };
    grads.push(g);
  }

  let grad = |ix: i32, iy: i32, iz: i32| -> [f32; 3] {
    let x = ix.rem_euclid(period);
    let y = iy.rem_euclid(period);
    let z = iz.rem_euclid(period);
    grads[((z * period + y) * period + x) as usize]
  };
  let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
  let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;

  let scale = period as f32 / size as f32;
  let mut data = Vec::with_capacity(size * size * size);

  for z in 0..size {
    let pz = (z as f32 + 0.5) * scale;
    let fz0 = pz.floor();
    let fz = pz - fz0;
    let iz = fz0 as i32;
    let wz = fade(fz);
    for y in 0..size {
      let py = (y as f32 + 0.5) * scale;
      let fy0 = py.floor();
      let fy = py - fy0;
      let iy = fy0 as i32;
      let wy = fade(fy);
      for x in 0..size {
        let px = (x as f32 + 0.5) * scale;
        let fx0 = px.floor();
        let fx = px - fx0;
        let ix = fx0 as i32;
        let wx = fade(fx);

        let corner = |dx: i32, dy: i32, dz: i32| -> f32 {
          let g = grad(ix + dx, iy + dy, iz + dz);
          g[0] * (fx - dx as f32) + g[1] * (fy - dy as f32) + g[2] * (fz - dz as f32)
        };
        let x00 = lerp(corner(0, 0, 0), corner(1, 0, 0), wx);
        let x10 = lerp(corner(0, 1, 0), corner(1, 1, 0), wx);
        let x01 = lerp(corner(0, 0, 1), corner(1, 0, 1), wx);
        let x11 = lerp(corner(0, 1, 1), corner(1, 1, 1), wx);
        let val = lerp(lerp(x00, x10, wy), lerp(x01, x11, wy), wz) * 1.15;

        data.push(((val * 0.75 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8);
      }
    }
  }
  data
}

/// Builds one variant of the disco fragment shader. `defines` is injected right after
/// `#version`, so the same file produces both the volumetric pass and the composite pass.
fn build_pass(defines: &str, tag: &str) -> ShaderProgram {
  let read = |p: &str| {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("Failed to read {p}: {e}"))
  };
  let vs = read(SCREEN_VS);
  let frag = read(FRAG_PATH).replacen(
    "#version 430 core",
    &format!("#version 430 core\n{defines}"),
    1,
  );
  ShaderProgram::from_vert_frag_cached(&vs, &frag, Some(tag))
    .unwrap_or_else(|e| panic!("{FRAG_PATH} [{tag}]: {e}"))
}

fn current_viewport() -> [i32; 4] {
  let mut vp = [0i32; 4];
  unsafe { glGetIntegerv(GL_VIEWPORT, vp.as_mut_ptr()); }
  vp
}

fn load_lights_from_file(path: &str) -> Result<Vec<SpotLight>, String> {
  let raw = fs::read_to_string(path).map_err(|e| format!("Failed to read {path}: {e}"))?;
  let lights: Vec<SpotLight> =
    serde_json::from_str(&raw).map_err(|e| format!("Failed to parse {path}: {e}"))?;
  if lights.len() > MAX_LIGHTS {
    eprintln!(
      "Warning: {path} has {} lights, only the first {MAX_LIGHTS} will be used",
      lights.len()
    );
  }
  Ok(lights)
}

struct LightUniforms {
  pos: i32,
  dir: i32,
  color: i32,
  intensity: i32,
  cos_inner: i32,
  cos_outer: i32,
  falloff: i32,
  beam_start_radius: i32,
  inc: i32,
  hits_ball: i32,
}

impl LightUniforms {
  fn new(p: &ShaderProgram, i: usize) -> Self {
    Self {
      pos: p.loc(&format!("lights[{i}].pos")),
      dir: p.loc(&format!("lights[{i}].dir")),
      color: p.loc(&format!("lights[{i}].color")),
      intensity: p.loc(&format!("lights[{i}].intensity")),
      cos_inner: p.loc(&format!("lights[{i}].cos_inner")),
      cos_outer: p.loc(&format!("lights[{i}].cos_outer")),
      falloff: p.loc(&format!("lights[{i}].falloff")),
      beam_start_radius: p.loc(&format!("lights[{i}].beam_start_radius")),
      inc: p.loc(&format!("lights[{i}].inc")),
      hits_ball: p.loc(&format!("lights[{i}].hits_ball")),
    }
  }
}

struct Uniforms {
  resolution: i32,
  target_size: i32,
  time: i32,
  cam_pos: i32,
  cam_target: i32,
  fov: i32,
  ball_radius: i32,
  ball_yaw: i32,
  tile_rows: i32,
  grout: i32,
  tile_tilt: i32,
  haze_density: i32,
  haze_noise: i32,
  haze_extinction: i32,
  haze_ambient: i32,
  phase_g: i32,
  volume_radius: i32,
  beam_gain: i32,
  beam_spread: i32,
  exposure: i32,
  room_min: i32,
  room_max: i32,
  cam_near: i32,
  cam_far: i32,
  procedural_room: i32,
  num_lights: i32,
  lights: [LightUniforms; MAX_LIGHTS],
}

impl Uniforms {
  // Locations that a given pass doesn't use (or the compiler optimised out) are -1,
  // and glUniform* silently ignores -1, so both passes can share this struct.
  fn new(p: &ShaderProgram) -> Self {
    Self {
      resolution: p.loc("resolution"),
      target_size: p.loc("target_size"),
      time: p.loc("time"),
      cam_pos: p.loc("cam_pos"),
      cam_target: p.loc("cam_target"),
      fov: p.loc("fov"),
      ball_radius: p.loc("ball_radius"),
      ball_yaw: p.loc("ball_yaw"),
      tile_rows: p.loc("tile_rows"),
      grout: p.loc("grout"),
      tile_tilt: p.loc("tile_tilt"),
      haze_density: p.loc("haze_density"),
      haze_noise: p.loc("haze_noise"),
      haze_extinction: p.loc("haze_extinction"),
      haze_ambient: p.loc("haze_ambient"),
      phase_g: p.loc("phase_g"),
      volume_radius: p.loc("volume_radius"),
      beam_gain: p.loc("beam_gain"),
      beam_spread: p.loc("beam_spread"),
      exposure: p.loc("exposure"),
      room_min: p.loc("room_min"),
      room_max: p.loc("room_max"),
      cam_near: p.loc("cam_near"),
      cam_far: p.loc("cam_far"),
      procedural_room: p.loc("procedural_room"),
      num_lights: p.loc("num_lights"),
      lights: std::array::from_fn(|i| LightUniforms::new(p, i)),
    }
  }

}

fn scene_mtime() -> Option<SystemTime> {
  fs::metadata(SCENE_PATH).and_then(|m| m.modified()).ok()
}

fn load_scene(assets: &mut AssetManager) -> Vec<SceneObject> {
  if !Path::new(SCENE_PATH).exists() {
    if let Ok(json) = serde_json::to_string_pretty(&SceneDesc::default()) {
      let _ = fs::write(SCENE_PATH, json);
    }
    return Vec::new();
  }
  let parsed = fs::read_to_string(SCENE_PATH)
    .map_err(|e| e.to_string())
    .and_then(|s| serde_json::from_str::<SceneDesc>(&s).map_err(|e| e.to_string()));
  match parsed {
    Ok(desc) => assets.build_scene(&desc),
    Err(e) => {
      eprintln!("Failed to load {SCENE_PATH}: {e}");
      Vec::new()
    }
  }
}

/// A spotlight that shines from `pos` towards `target`.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct SpotLight {
  pub pos: [f32; 3],
  pub target: [f32; 3],
  pub color: [f32; 3],
  pub intensity: f32,
  /// Half-angle of the cone in radians.
  pub cone_angle: f32,
  /// 0 = hard cone edge, 1 = fades from the very centre.
  pub softness: f32,
  /// Distance attenuation: 1 / (1 + falloff * d^2).
  pub falloff: f32,
  /// Beam radius at the lamp plane, in world units. Larger values push the virtual apex farther back.
  pub beam_start_radius: f32,
}

impl Default for SpotLight {
  fn default() -> Self {
    Self {
      pos: [0.0, 3.0, 0.0],
      target: [0.0, 0.0, 0.0],
      color: [1.0, 1.0, 1.0],
      intensity: 4.0,
      cone_angle: 0.28,
      softness: 0.35,
      falloff: 0.02,
      // Matches the previous shader constant: 0.07 * 0.9.
      beam_start_radius: 0.063,
    }
  }
}

impl SpotLight {
  /// Spotlight aimed at the ball (the origin) with sensible defaults.
  pub fn new(pos: [f32; 3], color: [f32; 3], intensity: f32) -> Self {
    Self {
      pos,
      color,
      intensity,
      ..Default::default()
    }
  }

  pub fn new_with_target(pos: [f32; 3], color: [f32; 3], intensity: f32, target: [f32; 3]) -> Self {
    let mut s = Self::new(pos, color, intensity);
    s.target = target;
    s
  }

  pub fn dir(&self) -> [f32; 3] {
    normalize([
      self.target[0] - self.pos[0],
      self.target[1] - self.pos[1],
      self.target[2] - self.pos[2],
    ])
  }

  /// (direction light -> ball centre, whether the cone can reach the ball).
  /// This used to be recomputed for every pixel in the shader.
  pub fn ball_info(&self, ball_radius: f32) -> ([f32; 3], bool) {
    let to_ball = [-self.pos[0], -self.pos[1], -self.pos[2]];
    let d = dot(to_ball, to_ball).sqrt().max(1e-4);
    let inc = [to_ball[0] / d, to_ball[1] / d, to_ball[2] / d];

    let cos_outer = self.cone_angle.cos();
    let sin_b = (ball_radius / d).min(1.0);
    let cos_b = (1.0 - sin_b * sin_b).max(0.0).sqrt();
    let sin_o = (1.0 - cos_outer * cos_outer).max(0.0).sqrt();
    let min_c = cos_outer * cos_b - sin_o * sin_b;

    let hits = cos_outer <= -cos_b || dot(self.dir(), inc) >= min_c;
    (inc, hits)
  }
}

/// Low-resolution RGBA16F target holding the haze (rgb = in-scattered light, a = transmittance).
struct VolumeTarget {
  fbo: u32,
  tex: u32,
  w: i32,
  h: i32,
}

impl VolumeTarget {
  fn size_for(vp: &[i32; 4], scale: f32) -> (i32, i32) {
    (
      ((vp[2] as f32 * scale).ceil() as i32).max(1),
      ((vp[3] as f32 * scale).ceil() as i32).max(1),
    )
  }

  fn new(w: i32, h: i32) -> Self {
    let mut prev_tex = 0;
    unsafe { glGetIntegerv(GL_TEXTURE_BINDING_2D, &mut prev_tex); }

    let tex = create_texture_2d(w, h, GL_RGBA16F, GL_RGBA, GL_FLOAT, GL_LINEAR, GL_CLAMP_TO_EDGE);

    let mut fbo = 0;
    unsafe {
      glBindTexture(GL_TEXTURE_2D, prev_tex as u32);
      glGenFramebuffers(1, &mut fbo);
      glBindFramebuffer(GL_FRAMEBUFFER, fbo);
      glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);
      assert_eq!(
        glCheckFramebufferStatus(GL_FRAMEBUFFER).0,
        GL_FRAMEBUFFER_COMPLETE.0,
        "disco volume framebuffer incomplete"
      );
      glBindFramebuffer(GL_FRAMEBUFFER, 0);
    }
    Self { fbo, tex, w, h }
  }

  fn destroy(&self) {
    unsafe {
      glDeleteFramebuffers(1, &self.fbo);
      glDeleteTextures(1, &self.tex);
    }
  }
}

pub struct DiscoScene {
  /// Full-resolution composite pass (ball, room, upsampled haze).
  pub program: ShaderProgram,
  /// Low-resolution haze / beam pass (the expensive one).
  volume_program: ShaderProgram,
  uniforms: Uniforms,
  vol_uniforms: Uniforms,
  target: VolumeTarget,
  pub noise_tex: u32,
  pub lights: Vec<SpotLight>,
  pub light_animator: DiscoLightAnimator,
  last_light_reload: Instant,
  pub assets: AssetManager,
  pub objects: Vec<SceneObject>,
  geometry: GeometryPass,
  scene_modified: Option<SystemTime>,
  last_scene_check: Instant,
  /// Draw the analytic box room where no geometry covers the pixel.
  pub procedural_room: bool,

  /// Resolution of the haze pass relative to the window (0.5 = a quarter of the pixels).
  pub volume_scale: f32,

  // ball
  pub yaw: f32,
  pub spin_speed: f32, // radians / second
  pub ball_radius: f32,
  pub tile_rows: i32,  // rows of mirrors pole to pole
  pub grout: f32,      // gap between tiles, radians of arc
  pub tile_tilt: f32,  // random misalignment per tile

  // haze / volumetrics
  pub haze_density: f32,
  pub haze_noise: f32,
  /// How strongly the mist hides what is behind it (higher = walls fade out sooner).
  pub haze_extinction: f32,
  /// Faint glow of the mist itself so it is visible outside the beams.
  pub haze_ambient: f32,
  pub phase_g: f32,
  /// Haze sphere radius around the origin. Must reach the farthest room corner.
  pub volume_radius: f32,
  pub beam_gain: f32,   // reflected rays from the tiles, 0 disables
  pub beam_spread: f32,
  pub exposure: f32,

  // room (axis-aligned box in world units; keep the camera and lamps inside it)
  pub room_min: [f32; 3],
  pub room_max: [f32; 3],

  // camera
  pub cam_pos: [f32; 3],
  pub cam_target: [f32; 3],
  pub fov: f32,
}

impl DiscoScene {
  pub fn new() -> Self {
    let program = build_pass("", "disco");
    let volume_program = build_pass("#define PASS_VOLUME", "disco_volume");
    let uniforms = Uniforms::new(&program);
    let vol_uniforms = Uniforms::new(&volume_program);
    let mut assets = AssetManager::new();
    let objects = load_scene(&mut assets);
    let scene_modified = scene_mtime();
    let geometry = GeometryPass::new(&current_viewport());

    let noise_bytes = generate_tileable_perlin_3d(NOISE_TEX_SIZE, NOISE_PERIOD, 1);
    let noise_tex = create_texture_3d_r8(NOISE_TEX_SIZE as i32, GL_LINEAR, GL_REPEAT, &noise_bytes);

    // Sampler bindings are program state: set them once instead of every frame.
    program.set_i32("noise_tex", 0);
    program.set_i32("vol_tex", 1);
    program.set_i32("g_depth", 2);
    program.set_i32("g_albedo", 3);
    program.set_i32("g_normal", 4);
    program.set_i32("g_emissive", 5);
    volume_program.set_i32("noise_tex", 0);
    volume_program.set_i32("g_depth", 2);

    let volume_scale = 0.5;
    let (tw, th) = VolumeTarget::size_for(&current_viewport(), volume_scale);
    let target = VolumeTarget::new(tw, th);

    let mut sweep_left = SpotLight::new([-4.2, 0.5, -1.5], [1.00, 0.50, 0.08], 4.0);
    sweep_left.target = [4.0, -1.5, 1.0]; // aims across the frame instead of at the ball
    sweep_left.cone_angle = 0.12;
    sweep_left.softness = 0.25;

    let default_lights = vec![
      SpotLight {
        target: [-4.0, 2.5, 1.0],
        cone_angle: 0.12,
        ..SpotLight::new([4.8, 0.4, -2.0], [1.00, 0.52, 0.10], 4.0)
      },
      sweep_left,
    ];

    let lights = if Path::new(LIGHTS_PATH).exists() {
      match load_lights_from_file(LIGHTS_PATH) {
        Ok(loaded) => loaded,
        Err(err) => {
          eprintln!("{err} (using default lights)");
          default_lights
        }
      }
    } else {
      if let Ok(json) = serde_json::to_string_pretty(&default_lights) {
        if let Err(err) = fs::write(LIGHTS_PATH, json) {
          eprintln!("Failed to write default lights to {LIGHTS_PATH}: {err}");
        }
      }
      default_lights
    };
    let cam_p = [2.9, 0.7, 10.0];
    let mut scene = Self {
      program,
      volume_program,
      uniforms,
      vol_uniforms,
      target,
      noise_tex,
      lights,
      light_animator: DiscoLightAnimator::new(),
      last_light_reload: Instant::now(),
      assets,
      objects,
      geometry,
      scene_modified,
      last_scene_check: Instant::now(),
      procedural_room: false,
      volume_scale,
      yaw: 0.0,
      spin_speed: 0.4,
      ball_radius: 0.6,
      tile_rows: 18,
      grout: 0.008,
      tile_tilt: 0.03,
      haze_density: 0.09,
      haze_noise: 0.9,
      haze_extinction: 1.0,
      haze_ambient: 0.03,
      phase_g: 0.4,
      volume_radius: 16.0, // was 10.0; must reach the farthest room corner
      beam_gain: 6.0,
      beam_spread: 0.035,
      exposure: 1.0,
      room_min: [-8.0, -3.0, -9.0],
      room_max: [8.0, 5.0, 12.0],
      cam_pos: cam_p,
      cam_target: Self::add([0.0, 0.0, -1.0], cam_p),
      fov: 50.0,
    };
    scene.warm_up();
    scene
  }

  fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
  }

  fn reload_lights_if_due(&mut self) {
    if self.last_light_reload.elapsed() < LIGHTS_RELOAD_INTERVAL {
      return;
    }

    self.last_light_reload = Instant::now();

    match load_lights_from_file(LIGHTS_PATH) {
      Ok(lights) => self.lights = lights,
      Err(err) => eprintln!("{err}"),
    }
  }

  fn reload_scene_if_due(&mut self) {
    if self.last_scene_check.elapsed() < LIGHTS_RELOAD_INTERVAL {
      return;
    }
    self.last_scene_check = Instant::now();
    let m = scene_mtime();
    if m != self.scene_modified {
      self.assets.clear_cache();
      self.objects = load_scene(&mut self.assets);
      self.scene_modified = m;
    }
  }

  /// Drivers compile / optimise GLSL lazily on the first draw, which is what caused the
  /// stall right after boot. Do that draw here (1-pixel viewport, then glFinish) so it
  /// happens during loading instead of in the first presented frames.
  fn warm_up(&mut self) {
    let vp = current_viewport();
    self.render_volume(vp, 0.0, true);
    self.bind_composite(vp, 0.0);
    unsafe {
      glViewport(0, 0, 1, 1);
      glDrawArrays(GL_TRIANGLES, 0, 3);
      glViewport(vp[0], vp[1], vp[2], vp[3]);
      glFinish();
    }
  }

  fn ensure_target(&mut self, vp: &[i32; 4]) {
    let (w, h) = VolumeTarget::size_for(vp, self.volume_scale);
    if w != self.target.w || h != self.target.h {
      self.target.destroy();
      self.target = VolumeTarget::new(w, h);
    }
  }

  /// Uploads every uniform for the currently bound program.
  fn upload_uniforms(&self, u: &Uniforms, res: [f32; 2], target: [f32; 2], time: f32) {
    let n = self.lights.len().min(MAX_LIGHTS);
    unsafe {
      glUniform2f(u.resolution, res[0], res[1]);
      glUniform2f(u.target_size, target[0], target[1]);
      glUniform1f(u.time, time);

      glUniform3f(u.cam_pos, self.cam_pos[0], self.cam_pos[1], self.cam_pos[2]);
      glUniform3f(u.cam_target, self.cam_target[0], self.cam_target[1], self.cam_target[2]);
      glUniform1f(u.fov, self.fov);

      glUniform1f(u.ball_radius, self.ball_radius);
      glUniform1f(u.ball_yaw, self.yaw);
      glUniform1i(u.tile_rows, self.tile_rows);
      glUniform1f(u.grout, self.grout);
      glUniform1f(u.tile_tilt, self.tile_tilt);

      glUniform1f(u.haze_density, self.haze_density);
      glUniform1f(u.haze_noise, self.haze_noise);
      glUniform1f(u.haze_extinction, self.haze_extinction);
      glUniform1f(u.haze_ambient, self.haze_ambient);
      glUniform1f(u.phase_g, self.phase_g);
      glUniform1f(u.volume_radius, self.volume_radius);
      glUniform1f(u.beam_gain, self.beam_gain);
      glUniform1f(u.beam_spread, self.beam_spread);
      glUniform1f(u.exposure, self.exposure);

      glUniform3f(u.room_min, self.room_min[0], self.room_min[1], self.room_min[2]);
      glUniform3f(u.room_max, self.room_max[0], self.room_max[1], self.room_max[2]);
      glUniform1f(u.cam_near, self.geometry.near);
      glUniform1f(u.cam_far, self.geometry.far);
      glUniform1i(u.procedural_room, self.procedural_room as i32);

      glUniform1i(u.num_lights, n as i32);
      for (i, base_light) in self.lights.iter().take(n).enumerate() {
        let l = self.light_animator.animate_light(i, base_light, self.ball_radius);
        let lu = &u.lights[i];
        let d = l.dir();
        let (inc, hits) = l.ball_info(self.ball_radius);
        glUniform3f(lu.pos, l.pos[0], l.pos[1], l.pos[2]);
        glUniform3f(lu.dir, d[0], d[1], d[2]);
        glUniform3f(lu.color, l.color[0], l.color[1], l.color[2]);
        glUniform1f(lu.intensity, l.intensity);
        glUniform1f(lu.cos_inner, (l.cone_angle * (1.0 - l.softness)).cos());
        glUniform1f(lu.cos_outer, l.cone_angle.cos());
        glUniform1f(lu.falloff, l.falloff);
        glUniform1f(lu.beam_start_radius, l.beam_start_radius);
        glUniform3f(lu.inc, inc[0], inc[1], inc[2]);
        glUniform1i(lu.hits_ball, hits as i32);
      }
    }
  }

  /// Pass 1: haze + reflected beams into the low-res target.
  /// Restores the framebuffer, viewport and blend state afterwards.
  fn render_volume(&mut self, vp: [i32; 4], time: f32, tiny: bool) {
    self.ensure_target(&vp);
    let (tw, th) = (self.target.w, self.target.h);

    let mut prev_fbo = 0;
    let mut blend = 0;
    unsafe {
      glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &mut prev_fbo);
      glGetIntegerv(GL_BLEND, &mut blend);
      glDisable(GL_BLEND); // alpha holds transmittance here, it must not be blended
      glActiveTexture(GL_TEXTURE0);
      glBindTexture(GL_TEXTURE_3D, self.noise_tex);
    }

    self.geometry.gbuffer.bind_depth();
    unsafe { glActiveTexture(GL_TEXTURE0); }
    self.volume_program.use_program();
    self.upload_uniforms(
      &self.vol_uniforms,
      [vp[2] as f32, vp[3] as f32],
      [tw as f32, th as f32],
      time,
    );

    unsafe {
      glBindFramebuffer(GL_FRAMEBUFFER, self.target.fbo);
      if tiny { glViewport(0, 0, 1, 1); } else { glViewport(0, 0, tw, th); }
      glDrawArrays(GL_TRIANGLES, 0, 3);

      glBindFramebuffer(GL_FRAMEBUFFER, prev_fbo as u32);
      glViewport(vp[0], vp[1], vp[2], vp[3]);
      if blend != 0 { glEnable(GL_BLEND); }
    }
  }

  /// Pass 2 setup: leaves the composite program bound; main's fullscreen draw runs it.
  fn bind_composite(&self, vp: [i32; 4], time: f32) {
    unsafe {
      glActiveTexture(GL_TEXTURE1);
      glBindTexture(GL_TEXTURE_2D, self.target.tex);
      glActiveTexture(GL_TEXTURE0);
      glBindTexture(GL_TEXTURE_3D, self.noise_tex);
    }
    self.geometry.gbuffer.bind_all();
    unsafe { glActiveTexture(GL_TEXTURE0); }
    self.program.use_program();
    let res = [vp[2] as f32, vp[3] as f32];
    self.upload_uniforms(&self.uniforms, res, res, time);
  }
}

impl Updater for DiscoScene {
  fn update(&mut self, ctx: &Context) {
    self.reload_lights_if_due();
    self.reload_scene_if_due();

    self.yaw = (self.yaw + self.spin_speed * ctx.delta_time) % std::f32::consts::TAU;
    self.light_animator.update(ctx.delta_time);

    // Physical pixel size (correct on high-DPI, and when the CRT FBO is bound).
    let vp = current_viewport();

    self.geometry.render(vp, self.cam_pos, self.cam_target, self.fov, &self.objects);
    self.render_volume(vp, ctx.time, false);
    self.bind_composite(vp, ctx.time);
  }
}