use std::{fs::{File, OpenOptions}, io::{BufRead, BufReader, Seek, SeekFrom, Write}};

use beryllium::events::{SDLK_a, SDLK_j, SDLK_k, SDLK_o, SDLK_p, SDLK_q, SDLK_s, SDLK_w};
use crate::{Context, input_handling::PressState, learn_opengl::GlProgram, mover::MoveData, program::{Mandelbrot, Updater}};


pub struct JuliaSet {
  base: Mandelbrot,

  julia_const: (f64, f64),
  julia_const_name: String,
  julia_const_speed: f64,

  saved_julia_consts: Vec<(f64, f64)>,
  saved_julia_const_index: usize,
  save_file: File,
}

impl JuliaSet {
  pub fn new(
    mover: MoveData,
    zoom_name: &str,
    pos_name: &str,
    frag_path: &str,
    julia_const_name: &str,
    julia_const_speed: f64,
    save_file_path: &str,
  ) -> JuliaSet {
    let mandelbrot = Mandelbrot::new(mover, zoom_name, pos_name, frag_path);
    
    let save_file = OpenOptions::new()
      .create(true)
      .read(true)
      .write(true)
      .open(save_file_path)
      .expect("file couldn't be created or opened");

    let mut set = JuliaSet {
      julia_const: (-0.70176, -0.3842),
      julia_const_name: julia_const_name.to_string(),
      julia_const_speed,
      saved_julia_consts: Vec::new(),
      saved_julia_const_index: 0,
      base: mandelbrot,
      save_file
     };
    set.saved_julia_consts = JuliaSet::read_save(&set.save_file);
    if set.saved_julia_consts.len() > 0 {
      set.clamp_index();
      set.update_julia_const();
    }
    set
  }

  pub fn save(&mut self) {
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let c = (round(self.julia_const.0), round(self.julia_const.1));
    self.save_file.seek(SeekFrom::End(0)).expect("could not move cursor");
    writeln!(self.save_file, "{},{}", c.0, c.1).expect("could not write to file");
    self.saved_julia_consts.push(c);
  }

  pub fn read_save(mut file: &File) -> Vec<(f64, f64)> {
    file.seek(SeekFrom::Start(0)).expect("could not move cursor");
    BufReader::new(file)
      .lines()
      .map_while(Result::ok)
      .filter_map(|line| {
        let (x, y) = line.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
      })
      .collect()
  }

  pub fn check_for_save(&mut self, ctx: &Context) {
    let input = ctx.input_handler.borrow();
    if input.get_key(SDLK_o).state == PressState::Down {
      self.saved_julia_consts = JuliaSet::read_save(&self.save_file);
      if self.saved_julia_consts.len() == 0 {
        return;
      }
      self.clamp_index();
    }
    if self.saved_julia_consts.len() == 0 {
      return;
    }
    
    if input.get_key(SDLK_j).state == PressState::Down && self.saved_julia_const_index > 0{
      self.saved_julia_const_index -= 1;
      self.clamp_index();
      self.update_julia_const();
      print!("index {}... coords: ({},{})\n", self.saved_julia_const_index, self.julia_const.0, self.julia_const.1);

    }
    if input.get_key(SDLK_k).state == PressState::Down {
      self.saved_julia_const_index += 1;
      self.clamp_index();
      self.update_julia_const();
      print!("index {}... coords: ({},{})\n", self.saved_julia_const_index, self.julia_const.0, self.julia_const.1);
    }
  }

  fn update_julia_const(&mut self){
    self.julia_const = self.saved_julia_consts.get(self.saved_julia_const_index).copied().unwrap();
  }

  fn clamp_index(&mut self) {
    self.saved_julia_const_index = self.saved_julia_const_index.clamp(0, self.saved_julia_consts.len().saturating_sub(1));
  }
  
}
impl Updater for JuliaSet {
  fn update(&mut self, ctx: &Context) {
    let input = ctx.input_handler.borrow();

    if input.is_key_active(SDLK_a) {
      self.julia_const.0 -= self.julia_const_speed;
    }
    if input.is_key_active(SDLK_s) {
      self.julia_const.0 += self.julia_const_speed;
    }
    if input.is_key_active(SDLK_q) {
      self.julia_const.1 -= self.julia_const_speed;
    }
    if input.is_key_active(SDLK_w) {
      self.julia_const.1 += self.julia_const_speed;
    }
    self.base.update(ctx);

    let split_x = Mandelbrot::to_emulated_double(self.julia_const.0);
    let split_y = Mandelbrot::to_emulated_double(self.julia_const.1);

    self.base.program.set_vec4(&self.julia_const_name, split_x.0, split_x.1, split_y.0, split_y.1);

    self.check_for_save(&ctx);
    
    if input.is_key_down(SDLK_p) { self.save(); }
  }
}