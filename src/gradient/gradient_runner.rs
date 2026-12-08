use std::{cell::RefCell, rc::Rc};

use crate::{gradient::{grid::Grid, grid_interactor::{GridInteractor}, grid_renderer::{GridRenderer}}, mover::MoveData, program::Updater};

pub struct Gradient {
  interactor: Rc<RefCell<GridInteractor>>,
  grid: Rc<RefCell<Grid>>,
  grid_renderer: Rc<RefCell<GridRenderer>>,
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
    tick_duration: f32
  ) -> Gradient {
    let grid = Rc::new(RefCell::new(Grid::new(w, h)));
    let grid_renderer = Rc::new(RefCell::new(
      GridRenderer::new(render_size_x, render_size_y, Rc::clone(&grid), mover)
    ));
    let grid_interactor = Rc::new(RefCell::new(
      GridInteractor::new(Rc::clone(&grid),Rc::clone(&grid_renderer), brush_radius)
    ));
    Gradient { interactor: grid_interactor, grid, grid_renderer, tick_duration, remaining_time: 0.0 } 
  }
}

impl Updater for Gradient {
  fn update(&mut self, ctx: &crate::Context) {
    let mut grid_rend = self.grid_renderer.borrow_mut();
    grid_rend.update(ctx);
    if self.remaining_time <= 0.0 {
      {
        let mut grid = self.grid.borrow_mut();
        grid.spread_fire();
      }
      grid_rend.update_container();
      self.remaining_time += self.tick_duration;
    }else {
      self.remaining_time += ctx.delta_time;
    }
  }
}