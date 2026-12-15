#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod learn_opengl;
mod program;
mod input_handling;
mod mover;
mod julia_set;
mod flow_field;
mod smoke;
mod gradient;
mod compute_ext;
mod util;
mod crt;
mod disco;

use crate::crt::{CrtEffect, CrtParams};
use crate::compute_ext::ComputeExt;
use crate::disco::disco::DiscoScene;
use crate::flow_field::Field;
use crate::gradient::gradient_runner::Gradient;
use crate::input_handling::*;
use crate::julia_set::JuliaSet;
use crate::mover::MoveData;
use crate::program::{Mandelbrot, Updater};
use crate::smoke::smoke_runner::Smoke;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use beryllium::events::{SDLK_1, SDLK_2, SDLK_c, SDLK_l, SDLK_m};
use beryllium::{
  video::GlSwapInterval, *,
};
use gl33::global_loader::*;
use gl33::*;
use learn_opengl::{
  self as learn,
  VertexArray,
  Buffer,
  BufferType,
};

const WINDOW_TITLE: &str = "Fractals";
type Vertex = [f32; 3];

fn random_in_range(min: f32, max: f32) -> f32 {
  min + rand::random::<f32>() * (max - min)
}

const VERTICES: [Vertex; 3] =
  [[-1.0, -1.0, 0.0], [-1.0, 3.0, 0.0], [3.0, -1.0, 0.0]];

pub struct Context {
  pub input_handler: Rc<RefCell<InputHandler>>,
  pub window_w: i32,
  pub window_h: i32,
  // Added time tracking fields
  pub time: f32,
  pub delta_time: f32,
  pub fps: f32,
}

fn main() {
  let sdl = Sdl::init(init::InitFlags::EVERYTHING);
  sdl.set_gl_context_major_version(4).unwrap();
  sdl.set_gl_context_minor_version(3).unwrap();
  sdl.set_gl_profile(video::GlProfile::Core).unwrap();
  
  let win_args = video::CreateWinArgs {
    title: WINDOW_TITLE,
    width: 900,
    height: 750,
    allow_high_dpi: true,
    borderless: false,
    resizable: false,
  };
  
  let win = sdl
    .create_gl_window(win_args)
    .expect("couldn't make a window and context");
  unsafe {
    load_global_gl(&|f_name| win.get_proc_address(f_name));
    let _ = win.set_swap_interval(GlSwapInterval::Vsync);
  }
  let compute_extern = unsafe {
    Rc::new(ComputeExt::load(|name| win.get_proc_address(name.as_ptr().cast())))
  };
  
  let version = unsafe { std::ffi::CStr::from_ptr(glGetString(GL_VERSION) as *const i8) };
  println!("OpenGL version: {:?}", version);
  
  learn::clear_color(0.2, 0.3, 0.3, 1.0);

  let vao = VertexArray::new().expect("Couldn't make vao");
  vao.bind();

  let vbo = Buffer::new().expect("Couldn't make vbo");
  vbo.bind(BufferType::Array);
  learn::buffer_data(
    BufferType::Array, 
    bytemuck::cast_slice(&VERTICES),
    GL_STATIC_DRAW
  );

  unsafe {
    glVertexAttribPointer(
      0,
      3,
      GL_FLOAT,
      0,
      size_of::<Vertex>().try_into().unwrap(),
      0 as *const _,
    );
    glEnableVertexAttribArray(0);
  }

  learn::polygon_mode(learn::PolygonMode::Fill);

  let resolotion = win.get_window_size();  
  let mut ctx = Context {
    input_handler: Rc::new(RefCell::new(InputHandler::new())),// make this rc?
    window_w: resolotion.0,
    window_h: resolotion.1,
    time: 0.0,
    delta_time: 0.0,
    fps: 0.0,
  };
  let mut vp = [0i32; 4];
  unsafe { glGetIntegerv(GL_VIEWPORT, vp.as_mut_ptr()); }
  let dpi_scale = vp[2] as f32 / resolotion.0 as f32;
  let grid_size = (400.0_f32, 400.0_f32);
  let init_zoom = 0.49_f64;
  let centered_pos = (
    (vp[2] as f64 - grid_size.0 as f64 / init_zoom) / 2.0,
    (vp[3] as f64 - grid_size.1 as f64 / init_zoom) / 2.0,
  );

  let mut crt = CrtEffect::new(vp[2], vp[3]);
  let mut crt_worlds = vec![false, true, true, true, false];
  let crt_params = vec![
    CrtParams::my_experiment(),
    CrtParams::amber_terminal(),
    CrtParams::green_terminal(),
  ];
  let mut params_indx = 0;
  crt.params = crt_params[params_indx];

  let mut worlds: Vec<Box<dyn Updater>> = vec![
    Box::new(Gradient::new(
      300, 
      300,
      400.0,
      400.0,
      MoveData::new_defaults(0.95, 3.0, centered_pos, init_zoom, false),
      3.0,
      0.0001,
      Rc::clone(&ctx.input_handler),
      resolotion,
      dpi_scale
    )),
    Box::new(Mandelbrot::new(
      MoveData::new(0.95,0.02), 
      "zoom", 
      "offset", 
      "assets/shaders/mandelbrot/mandelbrot.fs",
    )),
    Box::new(JuliaSet::new(
      MoveData::new(0.95,0.02), 
      "zoom", 
      "offset", 
      "assets/shaders/mandelbrot/julia-set.fs",
      "julia_const",
      0.001,
      "save-file.txt",
    )),
    Box::new(Smoke::start(
      ctx.window_w as f32, 
      ctx.window_h as f32, 
      600,
      500,
      1.0, 
      0.04, 
      Rc::clone(&ctx.input_handler),
      Rc::clone(&compute_extern),
    )),
    Box::new(DiscoScene::new()),
  ];
  let mut world_index = 4;

  let start_time = Instant::now();
  let mut last_frame_time = start_time;
  
  let mut fps_timer = start_time;
  let mut frames_this_second = 0;
  worlds[world_index].on_enable();
  
  'main_loop: loop {
    let current_time = Instant::now();
    ctx.delta_time = current_time.duration_since(last_frame_time).as_secs_f32();
    ctx.time = current_time.duration_since(start_time).as_secs_f32();
    last_frame_time = current_time;

    frames_this_second += 1;
    let fps_elapsed = current_time.duration_since(fps_timer).as_secs_f32();
    
    // Update FPS value every 0.5 seconds to make it readable (less jittery)
    if fps_elapsed >= 0.5 {
        ctx.fps = frames_this_second as f32 / fps_elapsed;
        frames_this_second = 0;
        fps_timer = current_time;
    }
    {
      let mut input = ctx.input_handler.borrow_mut();
      input.main_loop();
      while let Some((event, _remaining)) = sdl.poll_events() {
        if input.process_events(event) {
          break 'main_loop;
        }
      }
    }

    worlds[world_index].update(&ctx);
    {
      let (
        switch_world, 
        print_fps, 
        toggle_crt, 
        flick,
        change_params) = {
        let inp = ctx.input_handler.borrow();
          (inp.is_key_down(SDLK_1), 
          inp.is_key_down(SDLK_m), 
          inp.is_key_down(SDLK_c), 
          inp.is_key_down(SDLK_l),
          inp.is_key_down(SDLK_2))
        };
      if toggle_crt { crt_worlds[world_index] = !crt_worlds[world_index]; }
      if flick {
        crt.trigger_flicker_with(0.5,1.0);
        crt.trigger_glitch_with(
          random_in_range(0.2, 0.8),
          random_in_range(1.0, 10.0),
          random_in_range(0.35, 0.85),
        );
      }
      if change_params { params_indx = (params_indx + 1) % crt_params.len(); crt.params = crt_params[params_indx]}
      if switch_world {
        worlds[world_index].on_disable();
        world_index = (world_index + 1) % worlds.len();
        worlds[world_index].on_enable();
        let use_crt = crt_worlds[world_index];
        if use_crt {
          crt.trigger_flicker();
          crt.trigger_glitch_with(
          random_in_range(0.6, 1.2),
          random_in_range(0.4, 1.0),
          random_in_range(0.05, 0.85),
        );        }
      } else if print_fps {
        println!("{}", ctx.fps);
      } 
    }
    let use_crt = crt_worlds[world_index];

    unsafe {
      if use_crt { crt.begin(); }
      glClear(GL_COLOR_BUFFER_BIT);
      glDrawArrays(GL_TRIANGLES, 0, 3);
      if use_crt { crt.end(ctx.time); }
      win.swap_window();
    }
  }
}