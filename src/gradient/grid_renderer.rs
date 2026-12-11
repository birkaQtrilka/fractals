use crate::gradient::grid::Grid;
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
    let vert_shader = fs::read_to_string("assets/shaders/screen_uv.vs")
      .expect("Failed to read vertex shader file");
    let frag_shader = fs::read_to_string("assets/shaders/grid.fs")
      .expect("Failed to read fragment shader file");
    let program = ShaderProgram::from_vert_frag(&vert_shader, &frag_shader)
      .unwrap_or_else(|e| panic!("couldn't create program: {}", e));
    program.use_program();
    let g = grid.borrow();
    let mut texture= 0;
    unsafe {
      glGenTextures(1, &mut texture);
      glBindTexture(GL_TEXTURE_2D, texture);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST.0 as i32);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST.0 as i32);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE.0 as i32);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE.0 as i32);

      glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
      glTexImage2D(
        GL_TEXTURE_2D,
        0,
        GL_R8UI.0 as i32,
        g.w as i32,
        g.h as i32,
        0,
        GL_RED_INTEGER,
        GL_UNSIGNED_BYTE,
        std::ptr::null()
      );
    }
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

  pub fn update_container(&self) {
     unsafe {
      glBindTexture(GL_TEXTURE_2D, self.texture);
      glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
      let g = self.grid.borrow();
      glTexSubImage2D(
        GL_TEXTURE_2D,
        0,
        0, 0,
        g.w as i32,
        g.h as i32,
        GL_RED_INTEGER,
        GL_UNSIGNED_BYTE,
        g.container.as_ptr() as *const c_void,
      );
    }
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
      glUniform1i(self.program.get_unif_location("grid"), 0);
      glUniform1i(self.program.get_unif_location("width"),grid.w as i32);
      glUniform1i(self.program.get_unif_location("height"), grid.h as i32);
      glUniform2f(self.program.get_unif_location("grid_size"), self.size_x, self.size_y);
      glUniform2f(self.program.get_unif_location("offset"),self.mover.pos.0 as f32, self.mover.pos.1 as f32);
      glUniform2f(self.program.get_unif_location("scaling"),self.mover.zoom as f32, self.mover.zoom as f32);
    }
  }
}