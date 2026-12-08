use std::ffi::c_void;
use std::fs;
use ogl33::GL_CLAMP_TO_EDGE;
use ogl33::GL_NEAREST;
use ogl33::GL_R8;
use ogl33::GL_RED;
use ogl33::GL_TEXTURE_2D;
use ogl33::GL_TEXTURE_MAG_FILTER;
use ogl33::GL_TEXTURE_MIN_FILTER;
use ogl33::GL_TEXTURE_WRAP_S;
use ogl33::GL_TEXTURE_WRAP_T;
use ogl33::GL_TEXTURE0;
use ogl33::GL_UNPACK_ALIGNMENT;
use ogl33::GL_UNSIGNED_BYTE;
use ogl33::GLint;
use ogl33::GLuint;
use ogl33::glActiveTexture;
use ogl33::glBindTexture;
use ogl33::glGenTextures;
use ogl33::glPixelStorei;
use ogl33::glTexImage2D;
use ogl33::glTexParameteri;
use ogl33::glTexSubImage2D;
use ogl33::glUniform1i;
use ogl33::glUniform2f;
use queues::IsQueue;
use queues::Queue;
use rand;
use crate::mover::MoveData;
use crate::{learn_opengl::ShaderProgram, program::Updater};

pub struct Grid {
  pub w: usize,
  pub h: usize,
  pub render_size_x: f32,
  pub render_size_y: f32,
  pub program: ShaderProgram,
  tick_duration: f32,
  remaining_time: f32,
  mover: MoveData,
  container: Vec<u8>,
  texture: GLuint,
  pub burning: Queue<usize>
}

impl Grid {
  pub fn new(
    w: usize,
    h: usize,
    render_size_x: f32,
    render_size_y: f32,
    mover: MoveData,
    tick_duration: f32
  ) -> Grid {
    let vert_shader = fs::read_to_string("assets/shaders/screen_uv.vs")
      .expect("Failed to read vertex shader file");
    let frag_shader = fs::read_to_string("assets/shaders/grid.fs")
      .expect("Failed to read fragment shader file");
    let program = ShaderProgram::from_vert_frag(&vert_shader, &frag_shader)
      .unwrap_or_else(|e| panic!("couldn't create program: {}", e));
    program.use_program();
    let size: usize = w * h;
    let mut  container = vec![0; size];
    let radius = (std::cmp::min(w,h) / 2) as f32;
    let mid_x = (w / 2) as f32;
    let mid_y = (h / 2) as f32;

    for i in 0..size {
      let x = (i % w) as f32;
      let y = (i / w) as f32;
      // println!("{x}\n{y}");
      let mut chance =  (1.0 - (Grid::dist(x, y, mid_x, mid_y) / radius)).max(0.0);
      // println!("{}", chance);
      chance = Grid::ease(chance);
      let toss = rand::random_bool(chance as f64);
      if toss { container[i] = 255; }
      else  { container[i] = 0; }
    }
    let mut texture= 0;
    unsafe {
      glGenTextures(1, &mut texture);
      glBindTexture(GL_TEXTURE_2D, texture);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST as GLint);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST as GLint);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as GLint);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as GLint);

      glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
      glTexImage2D(
        GL_TEXTURE_2D,
        0,
        GL_R8 as GLint,
        w as i32,
        h as i32,
        0,
        GL_RED,
        GL_UNSIGNED_BYTE,
        std::ptr::null()
      );
    }

    let g = Grid {
      w,
      h,
      render_size_x,
      render_size_y,
      program,
      tick_duration,
      remaining_time: 0.0,
      mover,
      container,
      texture, 
      burning: Queue::new()
    };
    g.update_container();
    g
  }

  fn ease(t: f32) -> f32 {
    return t;
  }

  fn dist(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    ((x1-x2).powf(2.0) + (y1-y2).powf(2.0)).sqrt()
  } 

  fn update_container(&self) {
     unsafe {
      glBindTexture(GL_TEXTURE_2D, self.texture);
      glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
      glTexSubImage2D(
        GL_TEXTURE_2D,
        0,
        0, 0,
        self.w as i32,
        self.h as i32,
        GL_RED,
        GL_UNSIGNED_BYTE,
        self.container.as_ptr() as *const c_void,
      );
    }
  }

  fn spread_fire(&mut self) {
    while let Ok(index) = self.burning.remove() {
      let x = (index % self.w) as isize;
      let y = (index / self.w) as isize;
      
      for dy in -1..=1 {
        for dx in -1..=1 {
          if dx == 0 && dy == 0 { continue; }
          let (nx, ny) = (x + dx, y + dy);
          if nx < 0 || ny < 0 || nx >= self.w as isize || ny >= self.h as isize {
            continue;
          }
          let i = self.to_flat_arr_index(nx as usize, ny as usize);
          if self.container[i] == 0 {
            self.burning.add(i).unwrap();
            self.container[i] = 1;
          }
        }
      }
    }
    self.update_container();
  }

  fn to_flat_arr_index(&self, x: usize, y: usize) -> usize {
    y * self.w + x
  }

  pub fn is_wood(&self, index: usize) -> bool {
    self.container[index] == 0
  }

}

impl Updater for Grid {
  fn on_enable(&mut self) {
  }

  fn on_disable(&mut self) {
  }

  fn update(&mut self, ctx: &crate::Context) {
    self.mover.update(ctx);
    self.program.use_program();
    if self.remaining_time <= 0.0 {
      self.spread_fire();
      self.remaining_time += self.tick_duration;
    }else {
      self.remaining_time += ctx.delta_time;
    }

    unsafe {
      glActiveTexture(GL_TEXTURE0);              // pick texture unit 0
      glBindTexture(GL_TEXTURE_2D, self.texture);
      glUniform1i(self.program.get_unif_location("grid"), 0);
      glUniform1i(self.program.get_unif_location("width"),self.w as i32);
      glUniform1i(self.program.get_unif_location("height"), self.h as i32);
      glUniform2f(self.program.get_unif_location("grid_size"), self.render_size_x, self.render_size_y);
      glUniform2f(self.program.get_unif_location("offset"),self.mover.pos.0 as f32, self.mover.pos.1 as f32);
      glUniform2f(self.program.get_unif_location("scaling"),self.mover.zoom as f32, self.mover.zoom as f32);
    }
  }
  
}