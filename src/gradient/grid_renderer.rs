use crate::gradient::grid::Grid;
use crate::learn_opengl::{create_texture_2d, update_texture_2d, GlProgram};
use crate::mover::MoveData;
use crate::{learn_opengl::ShaderProgram, program::Updater};

use std::cell::RefCell;
use std::ffi::c_void;
use std::fs;
use std::rc::Rc;
use gl33::{GL_CLAMP_TO_EDGE, GL_R8UI, GL_RED_INTEGER};
use gl33::GL_NEAREST;
use gl33::GL_TEXTURE_2D;
use gl33::GL_TEXTURE_MAG_FILTER;
use gl33::GL_TEXTURE_MIN_FILTER;
use gl33::GL_TEXTURE_WRAP_S;
use gl33::GL_TEXTURE_WRAP_T;
use gl33::GL_TEXTURE0;
use gl33::GL_UNPACK_ALIGNMENT;
use gl33::GL_UNSIGNED_BYTE;
use gl33::global_loader::*;

pub struct GridRenderer {
  pub size_x: f32,
  pub size_y: f32,
  pub program: ShaderProgram,
  texture: u32,
  grid: Rc<RefCell<Grid>>,
  mover: MoveData
}

impl GridRenderer {
  pub fn new(
    size_x: f32,
    size_y: f32,
    grid: Rc<RefCell<Grid>>,
    mover: MoveData
  ) -> GridRenderer {
    let program = ShaderProgram::fullscreen("assets/shaders/grid.fs");
    program.use_program();
    let g = grid.borrow();
    let texture = create_texture_2d(g.w as i32, g.h as i32,
      GL_R8UI, GL_RED_INTEGER, GL_UNSIGNED_BYTE, GL_NEAREST, GL_CLAMP_TO_EDGE);
    drop(g);
    GridRenderer { 
      size_x,
      size_y,
      program,
      texture,
      grid, 
      mover
    }
  }

  pub fn zoom(&self) -> f32 {
    self.mover.zoom as f32
  }

  pub fn offset(&self) -> (f32, f32) {
    (self.mover.pos.0 as f32, self.mover.pos.1 as f32) 
  }

  pub fn cell_px(&self, grid_w: usize, grid_h: usize) -> (f32, f32) {
    (self.size_x / self.zoom() / grid_w as f32,
     self.size_y / self.zoom() / grid_h as f32)
  }

  pub fn update_container(&self) {
    let g = self.grid.borrow();
    update_texture_2d(self.texture, g.w as i32, g.h as i32,
      GL_RED_INTEGER, GL_UNSIGNED_BYTE, &g.container);
  }
}

impl Updater for GridRenderer {
  fn update(&mut self, ctx: &crate::Context) {
    self.mover.update(ctx);
    let grid = self.grid.borrow();
    self.program.use_program();
    unsafe {
      glActiveTexture(GL_TEXTURE0);              // pick texture unit 0
      glBindTexture(GL_TEXTURE_2D, self.texture);
    }
    self.program.set_i32("grid", 0);
    self.program.set_i32("width", grid.w as i32);
    self.program.set_i32("height", grid.h as i32);
    self.program.set_vec2("grid_size", self.size_x, self.size_y);
    self.program.set_vec2("offset", self.mover.pos.0 as f32, self.mover.pos.1 as f32);
    self.program.set_vec2("scaling", self.mover.zoom as f32, self.mover.zoom as f32);
  }
}