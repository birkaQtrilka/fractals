use gl33::global_loader::*;
use gl33::*;
use noise::{NoiseFn, Perlin};

use crate::learn_opengl::{create_texture_3d_r8, GlProgram, ShaderProgram};
use crate::program::Updater;
use crate::Context;

/// Must match MAX_LIGHTS in disco.fs.
const MAX_LIGHTS: usize = 8;
const NOISE_TEX_SIZE: usize = 32;

fn normalize(v: [f32; 3]) -> [f32; 3] {
  let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
  [v[0] / l, v[1] / l, v[2] / l]
}

/// Generates a seamlessly tileable 32x32x32 3D Perlin noise buffer (`u8`)
/// using a variance-normalized smoothstep cross-fade across periodic boundaries.
fn generate_tileable_perlin_3d(size: usize, period: f64, seed: u32) -> Vec<u8> {
  let perlin = Perlin::new(seed);
  let mut data = Vec::with_capacity(size * size * size);

  let weights = |t: f64| -> [f64; 2] {
    let s = t * t * (3.0 - 2.0 * t);
    let a = 1.0 - s;
    let b = s;
    let inv_norm = 1.0 / (a * a + b * b).sqrt();
    [a * inv_norm, b * inv_norm]
  };

  for z in 0..size {
    let wz = z as f64 / size as f64;
    let zw = weights(wz);
    for y in 0..size {
      let wy = y as f64 / size as f64;
      let yw = weights(wy);
      for x in 0..size {
        let wx = x as f64 / size as f64;
        let xw = weights(wx);

        let mut val = 0.0;
        for iz in 0..2 {
          for iy in 0..2 {
            for ix in 0..2 {
              let w = xw[ix] * yw[iy] * zw[iz];
              let sample = perlin.get([
                (wx - ix as f64) * period,
                (wy - iy as f64) * period,
                (wz - iz as f64) * period,
              ]);
              val += w * sample;
            }
          }
        }

        let byte = ((val * 0.75 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
        data.push(byte);
      }
    }
  }
  data
}

struct LightUniforms {
  pos: i32,
  dir: i32,
  color: i32,
  intensity: i32,
  cos_inner: i32,
  cos_outer: i32,
  falloff: i32,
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
    }
  }
}

struct Uniforms {
  resolution: i32,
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
  phase_g: i32,
  volume_radius: i32,
  beam_gain: i32,
  beam_spread: i32,
  exposure: i32,
  noise_tex: i32,
  num_lights: i32,
  lights: [LightUniforms; MAX_LIGHTS],
}

impl Uniforms {
  fn new(p: &ShaderProgram) -> Self {
    Self {
      resolution: p.loc("resolution"),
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
      phase_g: p.loc("phase_g"),
      volume_radius: p.loc("volume_radius"),
      beam_gain: p.loc("beam_gain"),
      beam_spread: p.loc("beam_spread"),
      exposure: p.loc("exposure"),
      noise_tex: p.loc("noise_tex"),
      num_lights: p.loc("num_lights"),
      lights: std::array::from_fn(|i| LightUniforms::new(p, i)),
    }
  }
}

/// A spotlight that shines from `pos` towards `target`.
#[derive(Clone, Copy)]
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
}

impl SpotLight {
  /// Spotlight aimed at the ball (the origin) with sensible defaults.
  pub fn new(pos: [f32; 3], color: [f32; 3], intensity: f32) -> Self {
    Self {
      pos,
      target: [0.0, 0.0, 0.0],
      color,
      intensity,
      cone_angle: 0.28,
      softness: 0.35,
      falloff: 0.02,
    }
  }

  fn dir(&self) -> [f32; 3] {
    normalize([
      self.target[0] - self.pos[0],
      self.target[1] - self.pos[1],
      self.target[2] - self.pos[2],
    ])
  }
}

pub struct DiscoScene {
  pub program: ShaderProgram,
  uniforms: Uniforms,
  pub noise_tex: u32,
  pub lights: Vec<SpotLight>,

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
  pub phase_g: f32,
  pub volume_radius: f32,
  pub beam_gain: f32,   // reflected rays from the tiles, 0 disables
  pub beam_spread: f32,
  pub exposure: f32,

  // camera
  pub cam_pos: [f32; 3],
  pub cam_target: [f32; 3],
  pub fov: f32,
}

impl DiscoScene {
  pub fn new() -> Self {
    let program = ShaderProgram::fullscreen("assets/shaders/disco/disco.fs");
    let uniforms = Uniforms::new(&program);

    // 8.0 Perlin periods across the 32^3 texture matches `q * 0.125` in disco.fs
    let noise_bytes = generate_tileable_perlin_3d(NOISE_TEX_SIZE, 8.0, 1);
    let noise_tex = create_texture_3d_r8(NOISE_TEX_SIZE as i32, GL_LINEAR, GL_REPEAT, &noise_bytes);
    program.set_i32("noise_tex", 0);

    let mut sweep_left = SpotLight::new([-4.2, 0.5, -1.5], [1.00, 0.50, 0.08], 7.0);
    sweep_left.target = [4.0, 2.5, 1.0]; // aims across the frame instead of at the ball
    sweep_left.cone_angle = 0.12;
    sweep_left.softness = 0.25;

    let lights = vec![
      // warm orange from the left
      SpotLight::new([-3.8, 0.4, -2.0], [1.00, 0.52, 0.10], 6.0),
      // amber / gold from the right
      // SpotLight::new([3.6, 1.6, -3.0], [1.00, 0.68, 0.15], 6.0),
      // violet from above, in front (off-screen)
      // SpotLight::new([0.6, 4.6, 2.0], [0.55, 0.25, 1.00], 5.0),
      // sweep_left, // disabled for testing
    ];

    Self {
      program,
      uniforms,
      noise_tex,
      lights,
      yaw: 0.0,
      spin_speed: 0.45,
      ball_radius: 1.0,
      tile_rows: 24,
      grout: 0.008,
      tile_tilt: 0.03,
      haze_density: 0.09,
      haze_noise: 0.6,
      phase_g: 0.4,
      volume_radius: 10.0,
      beam_gain: 6.0,
      beam_spread: 0.035,
      exposure: 1.0,
      cam_pos: [0.0, 0.7, 8.0],
      cam_target: [0.0, 0.0, 0.0],
      fov: 50.0,
    }
  }
}

impl Updater for DiscoScene {
  fn update(&mut self, ctx: &Context) {
    self.yaw = (self.yaw + self.spin_speed * ctx.delta_time) % std::f32::consts::TAU;

    // Physical pixel size (correct on high-DPI, and when the CRT FBO is bound).
    let mut vp = [0i32; 4];
    unsafe { glGetIntegerv(GL_VIEWPORT, vp.as_mut_ptr()); }

    let u = &self.uniforms;
    let n = self.lights.len().min(MAX_LIGHTS);

    self.program.use_program();
    unsafe {
      glActiveTexture(GL_TEXTURE0);
      glBindTexture(GL_TEXTURE_3D, self.noise_tex);
      glUniform1i(u.noise_tex, 0);

      glUniform2f(u.resolution, vp[2] as f32, vp[3] as f32);
      glUniform1f(u.time, ctx.time);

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
      glUniform1f(u.phase_g, self.phase_g);
      glUniform1f(u.volume_radius, self.volume_radius);
      glUniform1f(u.beam_gain, self.beam_gain);
      glUniform1f(u.beam_spread, self.beam_spread);
      glUniform1f(u.exposure, self.exposure);

      glUniform1i(u.num_lights, n as i32);
      for (i, l) in self.lights.iter().take(n).enumerate() {
        let lu = &u.lights[i];
        let d = l.dir();
        glUniform3f(lu.pos, l.pos[0], l.pos[1], l.pos[2]);
        glUniform3f(lu.dir, d[0], d[1], d[2]);
        glUniform3f(lu.color, l.color[0], l.color[1], l.color[2]);
        glUniform1f(lu.intensity, l.intensity);
        glUniform1f(lu.cos_inner, (l.cone_angle * (1.0 - l.softness)).cos());
        glUniform1f(lu.cos_outer, l.cone_angle.cos());
        glUniform1f(lu.falloff, l.falloff);
      }
    }
  }
}