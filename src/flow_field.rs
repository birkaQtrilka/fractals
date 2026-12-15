use image::ColorType;
use noise::{NoiseFn, Perlin};
use crate::learn_opengl::generate_texture;

pub struct Field {
  scale: f64,
}

impl Field {
  pub fn new(scale: f64, width: u32, height: u32) -> Field {
    let perlin = Perlin::new(1);

    let tex_arr = generate_texture(width, height, |x, y| {
      let raw = perlin.get([x as f64 / scale, y as f64 / scale]);
      let brightness = ((raw * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
      [brightness, brightness, brightness, 255]
    });

    image::save_buffer(
      "my_array_texture.png",
      &tex_arr,
      width,
      height,
      ColorType::Rgba8,
    ).expect("Failed to save image");

    Field { scale }
  }

  /// Generates a seamlessly tileable `size^3` `u8` buffer for a 3D `GL_R8` texture.
  pub fn generate_3d_r8(&self, size: usize, seed: u32) -> Vec<u8> {
    let perlin = Perlin::new(seed);
    let period = (size as f64 / self.scale).max(1.0);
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
                val += w * perlin.get([
                  (wx - ix as f64) * period,
                  (wy - iy as f64) * period,
                  (wz - iz as f64) * period,
                ]);
              }
            }
          }

          data.push(((val * 0.75 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8);
        }
      }
    }
    data
  }
}