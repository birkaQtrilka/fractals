use crate::disco::disco::SpotLight;

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
  a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
  [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ]
}

/// Rodrigues' rotation around a unit `axis`.
fn rotate_axis(v: [f32; 3], axis: [f32; 3], angle: f32) -> [f32; 3] {
  let (s, c) = angle.sin_cos();
  let k_cross_v = cross(axis, v);
  let k_dot_v = dot(axis, v);
  let one_minus_c = 1.0 - c;
  [
    v[0] * c + k_cross_v[0] * s + axis[0] * k_dot_v * one_minus_c,
    v[1] * c + k_cross_v[1] * s + axis[1] * k_dot_v * one_minus_c,
    v[2] * c + k_cross_v[2] * s + axis[2] * k_dot_v * one_minus_c,
  ]
}

/// Rotates a direction vector around its local right axis (tilt) and world Y axis (pan).
fn rotate_pan_tilt(v: [f32; 3], yaw: f32, pitch: f32) -> [f32; 3] {
  if dot(v, v) < 1e-8 {
    return v;
  }
  let up = [0.0, 1.0, 0.0];
  let right_raw = cross(v, up);
  let right_len2 = dot(right_raw, right_raw);
  let right = if right_len2 > 1e-6 {
    let inv = 1.0 / right_len2.sqrt();
    [right_raw[0] * inv, right_raw[1] * inv, right_raw[2] * inv]
  } else {
    [1.0, 0.0, 0.0]
  };
  let tilted = rotate_axis(v, right, pitch);
  rotate_axis(tilted, up, yaw)
}

/// Returns true for warm orange colors (high red, mid green, low blue).
fn is_orange(color: [f32; 3]) -> bool {
  let [r, g, b] = color;
  r > 0.5 && g > r * 0.2 && g < r * 0.8 && b < g * 0.6
}

/// Non-destructively animates `SpotLight`s using rotational and intensity offsets,
/// so the base light definitions can be hot-reloaded from JSON at any time.
pub struct DiscoLightAnimator {
  time: f64,
  pub pan_speed: f32,
  pub tilt_speed: f32,
  pub pan_amplitude: f32,
  pub tilt_amplitude: f32,
  pub orange_pulse_speed: f32,
  pub orange_min_intensity: f32,
  pub orange_max_intensity: f32,
}

impl Default for DiscoLightAnimator {
  fn default() -> Self {
    Self::new()
  }
}

impl DiscoLightAnimator {
  pub fn new() -> Self {
    Self {
      time: 0.0,
      pan_speed: 0.15,
      tilt_speed: 0.75,
      pan_amplitude: 0.15,
      tilt_amplitude: 0.012,
      orange_pulse_speed: 0.5,
      orange_min_intensity: 0.05,
      orange_max_intensity: 1.25,
    }
  }

  pub fn update(&mut self, delta_time: f32) {
    self.time += delta_time as f64;
  }

  /// Applies pan/tilt offsets around `base.pos` and pulsing intensity offsets (for orange lights)
  /// without mutating `base`.
  pub fn animate_light(&self, index: usize, base: &SpotLight, ball_radius: f32) -> SpotLight {
    let mut out = *base;
    let t = self.time as f32;

    // Give each light a distinct phase and alternating direction so beams criss-cross.
    let phase = index as f32 * 1.65;
    let dir_sign = if index % 2 == 0 { 1.0 } else { -1.0 };

    // Lights whose base cone hits the disco ball use a tighter sweep so they dance across
    // the ball without swinging completely off-target.
    let (_, hits_ball) = base.ball_info(ball_radius);
    let (pan_amp, tilt_amp) = if hits_ball {
      let dist = dot(base.pos, base.pos).sqrt().max(1e-4);
      let max_sweep = (ball_radius / dist).atan() + base.cone_angle * 0.5;
      (max_sweep, max_sweep * 0.75)
    } else {
      (self.pan_amplitude, self.tilt_amplitude)
    };

    let yaw_offset = dir_sign * pan_amp * (t * self.pan_speed + phase).sin();
    let tilt_offset = tilt_amp * (t * self.tilt_speed + phase * 1.37 + 0.7).sin();

    let offset_vec = [
      base.target[0] - base.pos[0],
      base.target[1] - base.pos[1],
      base.target[2] - base.pos[2],
    ];
    let rotated = rotate_pan_tilt(offset_vec, yaw_offset, tilt_offset);
    out.target = [
      base.pos[0] + rotated[0],
      base.pos[1] + rotated[1],
      base.pos[2] + rotated[2],
    ];

    if is_orange(base.color) {
      let pulse_phase = index as f32 * std::f32::consts::PI * 0.85;
      let wave = 0.5 - 0.5 * (t * self.orange_pulse_speed + pulse_phase).cos();
      let factor = self.orange_min_intensity
        + (self.orange_max_intensity - self.orange_min_intensity) * wave;
      out.intensity = base.intensity * factor;
    }

    out
  }
}