//! Tiny column-major matrix helpers (OpenGL layout, upload with transpose = false).
pub type Vec3 = [f32; 3];
pub type Mat4 = [f32; 16];

pub fn identity() -> Mat4 {
  [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}

/// a * b
pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
  let mut r = [0.0; 16];
  for c in 0..4 {
    for row in 0..4 {
      let mut s = 0.0;
      for k in 0..4 {
        s += a[k * 4 + row] * b[c * 4 + k];
      }
      r[c * 4 + row] = s;
    }
  }
  r
}

pub fn translation(t: Vec3) -> Mat4 {
  let mut m = identity();
  m[12] = t[0];
  m[13] = t[1];
  m[14] = t[2];
  m
}

pub fn scaling(s: Vec3) -> Mat4 {
  let mut m = identity();
  m[0] = s[0];
  m[5] = s[1];
  m[10] = s[2];
  m
}

pub fn rot_x(a: f32) -> Mat4 {
  let (s, c) = a.sin_cos();
  let mut m = identity();
  m[5] = c;
  m[6] = s;
  m[9] = -s;
  m[10] = c;
  m
}

/// Same handedness as `rot_y_cs` in disco.fs.
pub fn rot_y(a: f32) -> Mat4 {
  let (s, c) = a.sin_cos();
  let mut m = identity();
  m[0] = c;
  m[2] = -s;
  m[8] = s;
  m[10] = c;
  m
}

pub fn rot_z(a: f32) -> Mat4 {
  let (s, c) = a.sin_cos();
  let mut m = identity();
  m[0] = c;
  m[1] = s;
  m[4] = -s;
  m[5] = c;
  m
}

fn sub(a: Vec3, b: Vec3) -> Vec3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn dot(a: Vec3, b: Vec3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: Vec3, b: Vec3) -> Vec3 {
  [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: Vec3) -> Vec3 {
  let l = dot(a, a).sqrt().max(1e-12);
  [a[0] / l, a[1] / l, a[2] / l]
}

/// OpenGL perspective (vertical fov in degrees). Matches `camera_dir` in disco.fs
/// (symmetric frustum, `uv = (frag - 0.5 * res) / res.y`).
pub fn perspective(fov_y_deg: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
  let f = 1.0 / (fov_y_deg.to_radians() * 0.5).tan();
  let mut m = [0.0; 16];
  m[0] = f / aspect;
  m[5] = f;
  m[10] = (far + near) / (near - far);
  m[11] = -1.0;
  m[14] = 2.0 * far * near / (near - far);
  m
}

pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
  let f = norm(sub(target, eye));
  let s = norm(cross(f, up));
  let u = cross(s, f);
  [
    s[0], u[0], -f[0], 0.0,
    s[1], u[1], -f[1], 0.0,
    s[2], u[2], -f[2], 0.0,
    -dot(s, eye), -dot(u, eye), dot(f, eye), 1.0,
  ]
}
