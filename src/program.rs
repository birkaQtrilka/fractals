use std::{fs};

use gl33::global_loader::*;
use crate::{Context, learn_opengl::{GlProgram, ShaderProgram}, mover::MoveData};
use crate::util::log_map_range;

pub trait Updater {
  fn update(&mut self, ctx: &Context);
  fn on_enable(&mut self ) {}
  fn on_disable(&mut self) {}
}

pub struct Mandelbrot {
  mover: MoveData,
  zoom_name: String,
  pos_name: String,
  pub program: ShaderProgram,
}

impl Mandelbrot {
  pub fn new(
    mover: MoveData,
    zoom_name: &str,
    pos_name: &str,
    frag_path: &str,
  ) -> Mandelbrot 
    {
    let program = ShaderProgram::fullscreen(frag_path);
    program.use_program();

    Mandelbrot {
      mover,
      zoom_name: zoom_name.to_string(),
      pos_name: pos_name.to_string(),
      program,
    }
  }
  
  pub fn to_emulated_double(num: f64) -> (f32, f32) {
    let center_x_hi = num as f32; 
    let center_x_lo: f32 = (num - center_x_hi as f64) as f32;
    (center_x_hi, center_x_lo)
  }
}

impl Updater for Mandelbrot {
  fn update(&mut self, ctx: &Context) {
    self.program.use_program();

    // Process all currently pressed keys
    self.mover.update(ctx);

    let split_zoom = Self::to_emulated_double(self.mover.zoom);
    let split_x = Self::to_emulated_double(self.mover.pos.0);
    let split_y = Self::to_emulated_double(self.mover.pos.1);
    let new_val = log_map_range(self.mover.zoom, 1e-15, 1.0, 600, 20);
    self.program.set_vec2(&self.zoom_name, split_zoom.0, split_zoom.1);
    self.program.set_vec4(&self.pos_name, split_x.0, split_x.1, split_y.0, split_y.1);
    self.program.set_u32("max_iterations", new_val);
  }
}
