use std::{cell::RefCell, collections::VecDeque, rc::Rc};

use crate::{
  input_handling::{InputHandler, MouseButton, MouseEventData, MouseListener, MouseSubs},
  smoke::grid_gpu::GridGpu,
  util::{brush_range, dist, linear_falloff},
};

#[derive(Clone, Copy)]
pub struct VelocityData { pub i: usize, pub d_top: f32, pub d_left: f32 }

#[derive(Clone, Copy)]
pub struct SmokeData { pub i: usize, pub t: f32 }

pub struct GridInteractor {
  is_dragging: bool,
  pub velocity_q: VecDeque<VelocityData>,
  pub smoke_q: VecDeque<SmokeData>,
  /// Brush radius in pixels
  brush_radius: f32,
  velocity_force: f32,
  pressed_btn: MouseButton,
  grid: Rc<RefCell<GridGpu>>,
  subs: MouseSubs,
}

impl GridInteractor {
  pub fn new(grid: Rc<RefCell<GridGpu>>, brush_radius: f32, velocity_force: f32) -> Self {
    Self {
      is_dragging: false,
      velocity_q: VecDeque::new(),
      smoke_q: VecDeque::new(),
      brush_radius,
      velocity_force,
      pressed_btn: MouseButton::Left,
      grid,
      subs: MouseSubs::default(),
    }
  }

  pub fn attach(self_rc: &Rc<RefCell<Self>>, input: &mut InputHandler) {
    let subs = MouseSubs::attach(self_rc, input);
    self_rc.borrow_mut().subs = subs;
  }

  pub fn detach(self_rc: &Rc<RefCell<Self>>, input: &mut InputHandler) {
    let mut subs = std::mem::take(&mut self_rc.borrow_mut().subs);
    subs.detach(input);
  }
}

impl MouseListener for GridInteractor {
  fn on_mouse_down(&mut self, e: &MouseEventData) {
    self.is_dragging = true;
    if let Some(b) = e.button { self.pressed_btn = b; }
  }

  fn on_mouse_up(&mut self, _e: &MouseEventData) {
    self.is_dragging = false;
  }

  fn on_mouse_move(&mut self, e: &MouseEventData) {
    if !self.is_dragging || (e.delta_x == 0 && e.delta_y == 0) {
      return;
    }
    let pos = (e.x as f32, e.y as f32);
    let radius = self.brush_radius;
    let (cs, gw, gh) = {
      let g = self.grid.borrow();
      (g.cell_size, g.width, g.height)
    };
    let xs = brush_range(pos.0 / cs, radius / cs, gw);
    let ys = brush_range(pos.1 / cs, radius / cs, gh);

    if self.pressed_btn == MouseButton::Right {
      for cy in ys {
        for cx in xs.clone() {
          self.smoke_q.push_back(SmokeData { i: cy * gw + cx, t: 1.0 });
        }
      }
      return;
    }

    let force_x = e.delta_x as f32 * self.velocity_force;
    let force_y = e.delta_y as f32 * self.velocity_force;
    let weight = |edge: (f32, f32)| linear_falloff(dist(pos, edge), radius);

    for cy in ys {
      for cx in xs.clone() {
        let (x0, y0) = (cx as f32 * cs, cy as f32 * cs);
        let w_top = weight((x0 + cs / 2.0, y0));
        let w_left = weight((x0, y0 + cs / 2.0));
        if w_top > 0.0 || w_left > 0.0 {
          self.velocity_q.push_back(VelocityData {
            i: cy * gw + cx,
            d_top: force_y * w_top,
            d_left: force_x * w_left,
          });
        }
      }
    }
  }
}