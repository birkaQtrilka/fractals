use std::{cell::RefCell, rc::Rc};
use queues::{IsQueue};

use crate::{ gradient::{grid::Grid, grid_renderer::GridRenderer}, input_handling::{InputHandler, MouseButton, MouseEventData, MouseSubscription}};


pub struct GridInteractor {
  brush_radius: f32,

  is_dragging: bool,
  mouse_pressed_btn: MouseButton,
  grid: Rc<RefCell<Grid>>,
  grid_renderer: Rc<RefCell<GridRenderer>>,
  mouse_up_sub: Option<MouseSubscription>,
  mouse_down_sub: Option<MouseSubscription>,
  mouse_move_sub: Option<MouseSubscription>,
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
      mouse_down_sub: None,
      mouse_move_sub: None,
      mouse_up_sub: None,
      window_res,
      dpi_scale,
    }
  }

  fn mouse_to_cell(&self, mx: i32, my: i32) -> (f32, f32) {
    let r = self.grid_renderer.borrow();
    let (w, h) = {
      let g = self.grid.borrow();
      (g.w as f32, g.h as f32)
    };

    let fx = mx as f32 * self.dpi_scale;
    let fy = (self.window_res.1 as f32 - my as f32) * self.dpi_scale;

    let cell_px_x = r.size_x / r.zoom() / w;
    let cell_px_y = r.size_y / r.zoom() / h;

    let (ox, oy) = r.offset();
    let cx = (fx - ox) / cell_px_x;
    let cy = h - (fy - oy) / cell_px_y;

    (cx, cy)
  }

  pub fn attach(self_rc: &Rc<RefCell<Self>>, input: &mut InputHandler) {
    let mut borrow = self_rc.borrow_mut();
    let h = Rc::clone(self_rc);
    borrow.mouse_down_sub = Some(input.on_mouse_down(move |e| {
      h.borrow_mut().on_mouse_down(e);
    }));
    let h = Rc::clone(self_rc);
    borrow.mouse_up_sub = Some(input.on_mouse_up(move |_e| {
      h.borrow_mut().on_mouse_up();
    }));
    let h = Rc::clone(self_rc);
    borrow.mouse_move_sub = Some(input.on_mouse_move(move |e| {
      h.borrow_mut().on_mouse_move(e);
    }));
  }

  pub fn detach(self_rc: &Rc<RefCell<Self>>, input: &mut InputHandler) {
    let (sub_up, sub_down, sub_move) = {
        let mut borrow = self_rc.borrow_mut();
        (
            std::mem::take(&mut borrow.mouse_up_sub),
            std::mem::take(&mut borrow.mouse_down_sub),
            std::mem::take(&mut borrow.mouse_move_sub),
        )
    };
    
    if let Some(s) = sub_up {
        input.unsubscribe_mouse(s);
    }
    if let Some(s) = sub_down {
        input.unsubscribe_mouse(s);
    }
    if let Some(s) = sub_move {
        input.unsubscribe_mouse(s);
    }
  }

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

  fn on_mouse_up(&mut self) {
    self.is_dragging = false;
  }

  fn on_mouse_move(&mut self, e: &MouseEventData) {
    let (cx, cy) = self.mouse_to_cell(e.x, e.y);
    if !self.is_dragging {
      return;
    }
    // Prevent unnecessary loops if the mouse didn't actually move
    if e.delta_x == 0 && e.delta_y == 0 {
      return;
    }
    if self.mouse_pressed_btn == MouseButton::Right {
      return;
    }
    
    self.apply_brush(cx, cy);
  }

  fn apply_brush(&self, cx: f32, cy: f32) {
    let mut grid = self.grid.borrow_mut();
    let r = self.grid_renderer.borrow();
    let cell_px_x = r.size_x / r.zoom() / grid.w as f32;
    let cell_px_y = r.size_y / r.zoom() / grid.h as f32;

    let rx = self.brush_radius * self.dpi_scale / cell_px_x;
    let ry = self.brush_radius * self.dpi_scale / cell_px_y;

    let min_x = (cx - rx).floor().max(0.0) as usize;
    let max_x = ((cx + rx).ceil().max(0.0) as usize).min(grid.w);
    let min_y = (cy - ry).floor().max(0.0) as usize;
    let max_y = ((cy + ry).ceil().max(0.0) as usize).min(grid.h);

    
    for cy in min_y..max_y {
        for cx in min_x..max_x {
          let p_index = cy * grid.w + cx;
          if grid.is_wood(p_index) {
            grid.burn(p_index);
          }
        }
      }
  }
}