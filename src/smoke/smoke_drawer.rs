use std::{cell::RefCell, fs, rc::Rc};

use gl33::*;
use gl33::global_loader::*;

use crate::{Context, learn_opengl::{GlProgram, ShaderProgram, create_texture_2d, update_texture_2d}, program::Updater, smoke::grid_gpu::GridGpu};


pub struct SmokeDrawer {
  grid: Rc<RefCell<GridGpu>>,
  pixel_size: f32,

  program: ShaderProgram,
  texture_id: u32,
}

impl SmokeDrawer {
  pub fn new(grid: Rc<RefCell<GridGpu>>, pixel_size: f32) -> SmokeDrawer {
    let program = ShaderProgram::fullscreen("assets/shaders/smoke.fs");
    program.use_program();

    program.set_i32("gridTexture", 0);

    // Create the OpenGL texture
    let (w, h) = { let g = grid.borrow(); (g.width as i32, g.height as i32) };
    let texture_id = create_texture_2d(w, h, GL_R32F, GL_RED, GL_FLOAT, GL_NEAREST, GL_CLAMP_TO_EDGE);


    SmokeDrawer {
      grid,
      pixel_size,
      program,
      texture_id,
    }
  }
}

impl Updater for SmokeDrawer {
  fn update(&mut self, ctx: &Context) {
    let grid_ref = self.grid.borrow();
    self.program.use_program();

    unsafe {
      let cell_size = grid_ref.cell_size;
      let grid_w = grid_ref.width as f32 * cell_size;
      let grid_h = grid_ref.height as f32 * cell_size;

      self.program.set_f32("size", self.pixel_size);
      self.program.set_f32("cellSize", cell_size);
      self.program.set_vec2("gridSize", grid_w, grid_h);
      self.program.set_vec2_i32("resolution", ctx.window_w, ctx.window_h);

      glActiveTexture(GL_TEXTURE0);
      update_texture_2d(self.texture_id, grid_ref.width as i32, grid_ref.height as i32,
        GL_RED, GL_FLOAT, &grid_ref.smoke);
    }
  }
}