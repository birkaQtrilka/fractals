use std::{cell::RefCell, rc::Rc};

use crate::{ gradient::{grid::Grid, grid_renderer::GridRenderer}, input_handling::{InputHandler, MouseButton, MouseEventData, MouseListener, MouseSubs}};
use crate::util::brush_range;


pub struct GridInteractor {
  brush_radius: f32,

  is_dragging: bool,
  mouse_pressed_btn: MouseButton,
  grid: Rc<RefCell<Grid>>,
  grid_renderer: Rc<RefCell<GridRenderer>>,
  subs: MouseSubs,
  window_res: (i32, i32),
  dpi_scale: f32,
}

impl GridInteractor {
  pub fn new(grid: Rc<RefCell<Grid>>, grid_renderer: Rc<RefCell<GridRenderer>>, brush_radius: f32, window_res: (i32, i32), dpi_scale: f32) -> GridInteractor {
    GridInteractor {
      is_dragging: false,
      brush_radius,
      mouse_pressed_btn: MouseButton::Left,
      grid,
      grid_renderer,
      subs: MouseSubs::default(),
      window_res,
      dpi_scale,
    }
  }

  fn mouse_to_cell(&self, mx: i32, my: i32) -> (f32, f32) {
    let r = self.grid_renderer.borrow();
    let (w, h) = { let g = self.grid.borrow(); (g.w, g.h) };
    let (cell_px_x, cell_px_y) = r.cell_px(w, h);
    let (ox, oy) = r.offset();
    let fx = mx as f32 * self.dpi_scale;
    let fy = (self.window_res.1 as f32 - my as f32) * self.dpi_scale;
    ((fx - ox) / cell_px_x, h as f32 - (fy - oy) / cell_px_y)
  }

  pub fn attach(self_rc: &Rc<RefCell<Self>>, input: &mut InputHandler) {
    let subs = MouseSubs::attach(self_rc, input);
    self_rc.borrow_mut().subs = subs;
  }

  pub fn detach(self_rc: &Rc<RefCell<Self>>, input: &mut InputHandler) {
    let mut subs = std::mem::take(&mut self_rc.borrow_mut().subs);
    subs.detach(input);
  }

  fn apply_brush(&self, cx: f32, cy: f32) {
    let mut grid = self.grid.borrow_mut();
    let (cell_px_x, cell_px_y) = self.grid_renderer.borrow().cell_px(grid.w, grid.h);
    let radius_px = self.brush_radius * self.dpi_scale;
    let xs = brush_range(cx, radius_px / cell_px_x, grid.w);
    let ys = brush_range(cy, radius_px / cell_px_y, grid.h);
    for y in ys {
      for x in xs.clone() {
        let i = y * grid.w + x;
        if grid.is_wood(i) { grid.burn(i); }
      }
    }
  }
}

impl MouseListener for GridInteractor {
  fn on_mouse_down(&mut self, e: &MouseEventData) {
    self.is_dragging = true;
    self.mouse_pressed_btn = e.button.unwrap();
    
    if self.mouse_pressed_btn == MouseButton::Right {
      self.grid.borrow_mut().reset();
      return;
    }
    
    let (cx, cy) = self.mouse_to_cell(e.x, e.y);
    self.apply_brush(cx, cy);
  }

  fn on_mouse_up(&mut self, _e: &MouseEventData) {
    self.is_dragging = false;
  }

  fn on_mouse_move(&mut self, e: &MouseEventData) {
    if !self.is_dragging
      || self.mouse_pressed_btn == MouseButton::Right
      || (e.delta_x == 0 && e.delta_y == 0)
    {
      return;
    }
    let (cx, cy) = self.mouse_to_cell(e.x, e.y);
    self.apply_brush(cx, cy);
  }

}