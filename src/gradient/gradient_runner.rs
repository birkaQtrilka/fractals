use std::{cell::RefCell, rc::Rc};

use queues::IsQueue;

use crate::{gradient::{grid::Grid, grid_interactor::GridInteractor, grid_renderer::GridRenderer}, input_handling::InputHandler, mover::MoveData, program::Updater};

pub struct Gradient {
  interactor: Rc<RefCell<GridInteractor>>,
  grid: Rc<RefCell<Grid>>,
  grid_renderer: Rc<RefCell<GridRenderer>>,
  input: Rc<RefCell<InputHandler>>,
  tick_duration: f32,
  remaining_time: f32,
}

impl Gradient {
  pub fn new(
    w: usize,
    h: usize,
    render_size_x: f32, 
    render_size_y: f32,
    mover: MoveData,
    brush_radius: f32,
    tick_duration: f32,
    input: Rc<RefCell<InputHandler>>,
    resolution: (i32, i32),
    dpi_scale: f32
  ) -> Gradient {
    let grid = Rc::new(RefCell::new(Grid::new(w, h)));
    let grid_renderer = Rc::new(RefCell::new(
      GridRenderer::new(render_size_x, render_size_y, Rc::clone(&grid), mover)
    ));
    let grid_interactor = Rc::new(RefCell::new(
      GridInteractor::new(Rc::clone(&grid),Rc::clone(&grid_renderer), brush_radius, resolution, dpi_scale)
    ));
    Gradient { interactor: grid_interactor, grid, grid_renderer, tick_duration, remaining_time: 0.0, input } 
  }
  
}

impl Updater for Gradient {
  fn on_enable(&mut self) {
    GridInteractor::attach(&self.interactor, &mut self.input.borrow_mut());
  }

  fn on_disable(&mut self) {
    GridInteractor::detach(&self.interactor, &mut self.input.borrow_mut());
  }

  fn update(&mut self, ctx: &crate::Context) {
    let mut grid_rend = self.grid_renderer.borrow_mut();
    grid_rend.update(ctx);

    if self.tick_duration <= 0.0 {
      self.grid.borrow_mut().spread_fire();
      grid_rend.update_container();
      return;
    }

    self.remaining_time -= ctx.delta_time.min(0.1);

    let mut ticked = false;
    let mut ticks = 0;
    let max_ticks_per_frame = 1000;

    while self.remaining_time <= 0.0 && ticks < max_ticks_per_frame {
      self.grid.borrow_mut().spread_fire();
      self.remaining_time += self.tick_duration;
      ticks += 1;
      ticked = true;
    }

    // Upload to GPU once per frame after all ticks for this frame are done
    if ticked {
      grid_rend.update_container();
    }
  }
}