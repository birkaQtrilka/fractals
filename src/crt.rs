//! Reusable CRT / retro-TV post-process.
//!
//! Per frame:
//!   crt.begin();      // scene now renders into an offscreen texture
//!   ...draw scene...  // (glClear + glDrawArrays, exactly as before)
//!   crt.end(time);    // curved, scanlined result is drawn to the real screen
//!
//! The scene's own shaders don't need to change at all.
//! Assumes the fullscreen-triangle VAO is bound (it is, in main.rs).

use gl33::*;
use gl33::global_loader::*;

use crate::learn_opengl::{create_texture_2d, GlProgram, ShaderProgram};

/// Texture unit the scene texture is bound to while the CRT pass runs.
/// Unit 1 so we never disturb whatever the scenes keep on unit 0.
const SCENE_UNIT: i32 = 1;

#[derive(Clone, Copy)]
pub struct CrtParams {
  /// Barrel distortion strength. 0 = flat, ~0.3 = classic TV, 0.6+ = fishbowl.
  pub curvature: f32,
  /// 0..1, how dark the gaps between scanlines are.
  pub scanline_intensity: f32,
  /// Scanline period in physical pixels.
  pub scanline_size: f32,
  /// 0..1, strength of the RGB phosphor stripes.
  pub mask_strength: f32,
  /// Chromatic aberration, grows towards the screen edges.
  pub aberration: f32,
  /// Soft bloom around bright areas.
  pub glow: f32,
  /// Darkening towards the corners.
  pub vignette: f32,
  /// Subtle brightness flicker.
  pub flicker: f32,
  /// Static / film grain.
  pub noise: f32,
  /// Compensates for brightness lost to scanlines and the mask.
  pub brightness: f32,
  /// 0 = full colour, 1 = monochrome (tinted by `tint`).
  pub mono: f32,
  pub tint: [f32; 3],
}

impl Default for CrtParams {
  fn default() -> Self {
    Self {
      curvature: 0.3,
      scanline_intensity: 0.35,
      scanline_size: 4.0,
      mask_strength: 0.2,
      aberration: 0.003,
      glow: 0.15,
      vignette: 0.3,
      flicker: 0.01,
      noise: 0.03,
      brightness: 1.3,
      mono: 0.0,
      tint: [1.0, 1.0, 1.0],
    }
  }
}

impl CrtParams {
  /// Old green-phosphor terminal look.
  pub fn green_terminal() -> Self {
    Self { mono: 1.0, tint: [0.3, 1.0, 0.4], glow: 0.3, ..Self::default() }
  }

  /// Amber monitor look.
  pub fn amber_terminal() -> Self {
    Self { mono: 1.0, tint: [1.0, 0.65, 0.15], glow: 0.3, ..Self::default() }
  }

  pub fn my_experiment() -> Self {
    Self {
      curvature: 0.3,
      scanline_intensity: 0.1,
      scanline_size: 20.0,
      mask_strength: 0.2,
      aberration: 0.003,
      glow: 0.15,
      vignette: 0.3,
      flicker: 0.01,
      noise: 0.01,
      brightness: 1.3,
      mono: 0.0,
      tint: [1.0, 1.0, 1.0],
    }
  }
}

/// Output of a `FlickerBurst` sample, applied on top of `CrtParams`.
#[derive(Clone, Copy, Debug)]
pub struct FlickerSample {
  pub brightness_mult: f32,
  pub flicker_add: f32,
  pub noise_add: f32,
  pub aberration_add: f32,
}

impl Default for FlickerSample {
  fn default() -> Self {
    Self {
      brightness_mult: 1.0,
      flicker_add: 0.0,
      noise_add: 0.0,
      aberration_add: 0.0,
    }
  }
}

/// Self-contained decaying CRT power-on / glitch flicker effect.
#[derive(Clone, Copy, Debug)]
pub struct FlickerBurst {
  pub duration: f32,
  pub intensity: f32,
  active: bool,
  start_time: Option<f32>,
}

impl FlickerBurst {
  pub fn new(duration: f32, intensity: f32) -> Self {
    Self {
      duration,
      intensity,
      active: false,
      start_time: None,
    }
  }

  /// Start (or restart) the flicker burst on the next sampled frame.
  pub fn trigger(&mut self) {
    self.active = true;
    self.start_time = None;
  }

  /// Start (or restart) the flicker burst with custom duration and intensity.
  pub fn trigger_with(&mut self, duration: f32, intensity: f32) {
    self.duration = duration;
    self.intensity = intensity;
    self.trigger();
  }

  pub fn is_active(&self) -> bool {
    self.active
  }

  pub fn sample(&mut self, time: f32) -> FlickerSample {
    if !self.active || self.duration <= 0.0 {
      self.active = false;
      return FlickerSample::default();
    }

    let start = *self.start_time.get_or_insert(time);
    let elapsed = (time - start).max(0.0);
    if elapsed >= self.duration {
      self.active = false;
      self.start_time = None;
      return FlickerSample::default();
    }

    let t = elapsed / self.duration;
    let envelope = (1.0 - t) * (1.0 - t);
    let strength = envelope * self.intensity;

    // Inharmonic waves + irregular voltage-drop stutters
    let wave = (elapsed * 47.0).sin() * 0.5
      + (elapsed * 83.0).sin() * 0.3
      + (elapsed * 131.0).cos() * 0.2;
    let stutter = if (elapsed * 29.0).sin() + (elapsed * 53.0).cos() < -0.4 {
      0.2
    } else {
      1.0
    };

    let drop = (1.0 - stutter) * strength;
    let brightness_mult = (1.0 - drop + wave * 0.25 * strength).max(0.05);

    FlickerSample {
      brightness_mult,
      flicker_add: 0.12 * strength,
      noise_add: 0.12 * strength,
      aberration_add: 0.012 * strength,
    }
  }
}

#[derive(Clone, Copy, Debug)]
pub struct GlitchSample {
  pub pos: f32,
  pub width: f32,
  pub strength: f32,
}

impl Default for GlitchSample {
  fn default() -> Self {
    Self { pos: 0.5, width: 0.1, strength: 0.0 }
  }
}

/// Self-contained moving jagged scan-band effect (VHS / hologram glitch).
#[derive(Clone, Copy, Debug)]
pub struct GlitchBand {
  pub duration: f32,
  pub intensity: f32,
  pub width: f32,
  /// Normalized UV y where the band starts (1.0 = top, 0.0 = bottom in standard GL UVs).
  pub start_y: f32,
  /// Normalized UV y where the band ends.
  pub end_y: f32,
  active: bool,
  start_time: Option<f32>,
}

impl GlitchBand {
  pub fn new(duration: f32, intensity: f32, width: f32, start_y: f32, end_y: f32) -> Self {
    Self {
      duration,
      intensity,
      width,
      start_y,
      end_y,
      active: false,
      start_time: None,
    }
  }

  /// Start (or restart) the moving glitch band.
  pub fn trigger(&mut self) {
    self.active = true;
    self.start_time = None;
  }

  /// Start (or restart) with custom duration, intensity, and starting position.
  pub fn trigger_with(&mut self, duration: f32, intensity: f32, start_y: f32) {
    self.duration = duration;
    self.intensity = intensity;
    self.start_y = start_y;
    self.trigger();
  }

  pub fn is_active(&self) -> bool {
    self.active
  }

  pub fn sample(&mut self, time: f32) -> GlitchSample {
    if !self.active || self.duration <= 0.0 {
      self.active = false;
      return GlitchSample::default();
    }

    let start = *self.start_time.get_or_insert(time);
    let elapsed = (time - start).max(0.0);
    if elapsed >= self.duration {
      self.active = false;
      self.start_time = None;
      return GlitchSample::default();
    }

    let t = elapsed / self.duration;
    let fade_in = (t / 0.1).clamp(0.0, 1.0);
    let fade_out = ((1.0 - t) / 0.35).clamp(0.0, 1.0);
    let envelope = fade_in * fade_out;

    // Subtle electrical flutter while travelling downward
    let pulse = 0.8 + 0.2 * (elapsed * 45.0).sin();
    let pos = self.start_y + (self.end_y - self.start_y) * t;

    GlitchSample {
      pos,
      width: self.width,
      strength: self.intensity * envelope * pulse,
    }
  }
}

pub struct CrtEffect {
  fbo: u32,
  scene_tex: u32,
  width: i32,
  height: i32,
  program: ShaderProgram,
  /// Tweak these at any time, they're uploaded every frame.
  pub params: CrtParams,
  pub flicker_burst: FlickerBurst,
  pub glitch_band: GlitchBand,
}

impl CrtEffect {
  /// `width`/`height` must be the size of the real framebuffer in *physical*
  /// pixels (the GL viewport size, not the logical window size on HiDPI).
  pub fn new(width: i32, height: i32) -> Self {
    let program = ShaderProgram::fullscreen("assets/shaders/crt.fs");
    program.set_i32("scene", SCENE_UNIT);

    let scene_tex = create_texture_2d(
      width, height,
      GL_RGBA8, GL_RGBA, GL_UNSIGNED_BYTE,
      GL_LINEAR, GL_CLAMP_TO_EDGE,
    );

    let mut fbo = 0;
    unsafe {
      glGenFramebuffers(1, &mut fbo);
      glBindFramebuffer(GL_FRAMEBUFFER, fbo);
      glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, scene_tex, 0);
      let status = glCheckFramebufferStatus(GL_FRAMEBUFFER);
      assert!(status.0 == GL_FRAMEBUFFER_COMPLETE.0, "CRT framebuffer is incomplete: {:#x}", status.0);
      glBindFramebuffer(GL_FRAMEBUFFER, 0);
    }

    let flicker_burst = FlickerBurst::new(0.65, 1.0);

    // Moves gently from upper screen (0.85) downward (0.35) over 0.7s.
    // (If your crt.fs flips uv.y, swap start_y/end_y to 0.15 and 0.65.)
    let mut glitch_band = GlitchBand::new(0.7, 1.0, 0.09, 0.85, 0.35);
    glitch_band.trigger();

    Self {
      fbo,
      scene_tex,
      width,
      height,
      program,
      params: CrtParams::default(),
      flicker_burst,
      glitch_band,
    }
  }

  /// Trigger the flicker burst at any time.
  pub fn trigger_flicker(&mut self) {
    self.flicker_burst.trigger();
  }

  /// Trigger the flicker burst with a custom duration (seconds) and intensity.
  pub fn trigger_flicker_with(&mut self, duration: f32, intensity: f32) {
    self.flicker_burst.trigger_with(duration, intensity);
  }

  /// Trigger the jagged glitch band at any time (e.g. on key press).
  pub fn trigger_glitch(&mut self) {
    self.glitch_band.trigger();
  }

  /// Trigger the jagged glitch band with custom duration, intensity, and start position.
  pub fn trigger_glitch_with(&mut self, duration: f32, intensity: f32, start_y: f32) {
    self.glitch_band.trigger_with(duration, intensity, start_y);
  }

  /// Redirect all following draw calls into the offscreen texture.
  pub fn begin(&self) {
    unsafe {
      glBindFramebuffer(GL_FRAMEBUFFER, self.fbo);
      glViewport(0, 0, self.width, self.height);
    }
  }

  /// Switch back to the screen and draw the offscreen texture through the CRT shader.
  pub fn end(&mut self, time: f32) {
    let f = self.flicker_burst.sample(time);
    let g = self.glitch_band.sample(time);
    let p = &self.params;
    let prog = &self.program;

    unsafe {
      glBindFramebuffer(GL_FRAMEBUFFER, 0);
      glViewport(0, 0, self.width, self.height);
      glActiveTexture(GL_TEXTURE1);
      glBindTexture(GL_TEXTURE_2D, self.scene_tex);
    }

    prog.use_program();
    prog.set_vec2("resolution", self.width as f32, self.height as f32);
    prog.set_f32("time", time);
    prog.set_f32("curvature", p.curvature);
    prog.set_f32("scanline_intensity", p.scanline_intensity);
    prog.set_f32("scanline_size", p.scanline_size);
    prog.set_f32("mask_strength", p.mask_strength);
    prog.set_f32("aberration", p.aberration + f.aberration_add);
    prog.set_f32("glow", p.glow);
    prog.set_f32("vignette", p.vignette);
    prog.set_f32("flicker", p.flicker + f.flicker_add);
    prog.set_f32("noise_amount", p.noise + f.noise_add);
    prog.set_f32("brightness", p.brightness * f.brightness_mult);
    prog.set_f32("mono", p.mono);
    prog.set_vec3("tint", p.tint[0], p.tint[1], p.tint[2]);

    prog.set_f32("glitch_pos", g.pos);
    prog.set_f32("glitch_width", g.width);
    prog.set_f32("glitch_strength", g.strength);

    unsafe {
      glDrawArrays(GL_TRIANGLES, 0, 3);
      glActiveTexture(GL_TEXTURE0); // leave things how scenes expect them
    }
  }

  /// CPU version of the shader's screen distortion. Maps a position on the
  /// *screen* (0..1) to the position in the *scene* (0..1) that is displayed
  /// there. Use it to correct mouse input in scenes that fill the screen.
  /// (Symmetric in y, so it works with top-down or bottom-up coordinates.)
  pub fn warp_uv(&self, uv: (f32, f32)) -> (f32, f32) {
    let (x, y) = (uv.0 * 2.0 - 1.0, uv.1 * 2.0 - 1.0);
    let ox = y.abs() * self.params.curvature;
    let oy = x.abs() * self.params.curvature;
    ((x + x * ox * ox) * 0.5 + 0.5, (y + y * oy * oy) * 0.5 + 0.5)
  }
}