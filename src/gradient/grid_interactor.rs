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
}

impl GridInteractor {
  pub fn new(grid: Rc<RefCell<Grid>>, grid_renderer: Rc<RefCell<GridRenderer>>, brush_radius: f32) -> GridInteractor {
    GridInteractor {
      is_dragging: false,
      brush_radius,
      mouse_pressed_btn: MouseButton::Left,
      grid,
      grid_renderer,
      mouse_down_sub: None,
      mouse_move_sub: None,
      mouse_up_sub: None
    }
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
  }

  fn on_mouse_up(&mut self) {
    self.is_dragging = false;
  }

  fn on_mouse_move(&mut self, e: &MouseEventData) {
    if !self.is_dragging {
      return;
    }

    let pos = (e.x as f32, e.y as f32);

    // Prevent unnecessary loops if the mouse didn't actually move
    if e.delta_x == 0 && e.delta_y == 0 {
      return;
    }

    let mut grid = self.grid.borrow_mut();
    let grid_renderer = self.grid_renderer.borrow();
    let cs_x = grid_renderer.size_x / grid.w as f32;
    let cs_y = grid_renderer.size_y / grid.h as f32;

    // Calculate a bounding box of cells to avoid checking the entire grid
    let min_x = ((pos.0 - self.brush_radius) / cs_x).max(0.0).floor() as usize;
    let max_x = (((pos.0 + self.brush_radius) / cs_x).ceil() as usize).min(grid.w);
    
    let min_y = ((pos.1 - self.brush_radius) / cs_y).max(0.0).floor() as usize;
    let max_y = (((pos.1 + self.brush_radius) / cs_y).ceil() as usize).min(grid.h);

    if self.mouse_pressed_btn == MouseButton::Right {
      return;
    }
    for cy in min_y..max_y {
        for cx in min_x..max_x {
          let p_index = cy * grid.w + cx;
          if grid.is_wood(p_index) {
            grid.burning.add(p_index).unwrap();
          }
        }
      }
  }
}