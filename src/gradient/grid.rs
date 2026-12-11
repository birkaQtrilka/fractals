use rand;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub struct Grid {
  pub w: usize,
  pub h: usize,
  pub container: Vec<u8>,
  // (Reverse(dist² from origin), cell index, origin x, origin y)
  pub burning: BinaryHeap<(Reverse<i64>, usize, i64, i64)>,
}

impl Grid {
  pub fn new(w: usize, h: usize) -> Grid {
    let size: usize = w * h;
    let container = vec![0; size];

    let mut g = Grid {
      w,
      h,
      container,
      burning: BinaryHeap::new(),
    };
    g.reset();
    g
  }

  pub fn reset(&mut self) {
    self.burning.clear(); // also avoids stale entries on re-reset

    let w = self.w;
    let h = self.h;
    let size = w * h;
    let radius = std::cmp::min(w, h) as f32 / 2.0;
    let mid_x = (w / 2) as f32;
    let mid_y = (h / 2) as f32;

    for i in 0..size {
      let x = (i % w) as f32;
      let y = (i / w) as f32;
      let dist = Grid::dist(x, y, mid_x, mid_y);

      let mut chance = (1.0 - (dist / radius)).max(0.1);
      chance = Grid::ease(chance);
      let toss = rand::random_bool(chance as f64);
      if toss { self.container[i] = 0; }
      else { self.container[i] = 255; }

      if toss && dist >= radius - radius * 0.21 && dist <= radius - radius * 0.2 {
        self.burn(i);
      }

      if toss && dist < radius * 0.02 {
        self.burn(i);
      }
    }
  }

  fn ease(t: f32) -> f32 {
    t
  }

  fn dist(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    ((x1 - x2).powf(2.0) + (y1 - y2).powf(2.0)).sqrt()
  }

  pub fn spread_fire(&mut self) {
    let mut burned = false;

    while !burned && let Some((_, index, ox, oy)) = self.burning.pop() {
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
            burned = true;
            // the neighbour inherits the origin of the fire that ignited it
            self.burn_from(i, ox, oy);
          }
        }
      }

      if !burned { self.container[index] = 51; }
    }
  }

  /// Ignite a cell as a brand-new fire source.
  pub fn burn(&mut self, i: usize) {
    let ox = (i % self.w) as i64;
    let oy = (i / self.w) as i64;
    self.burn_from(i, ox, oy);
  }

  /// Ignite a cell as part of a fire that started at (ox, oy).
  fn burn_from(&mut self, i: usize, ox: i64, oy: i64) {
    let x = (i % self.w) as i64;
    let y = (i / self.w) as i64;
    let d2 = (x - ox).pow(2) + (y - oy).pow(2);
    self.burning.push((Reverse(d2), i, ox, oy));
    self.container[i] = 50;
  }

  fn to_flat_arr_index(&self, x: usize, y: usize) -> usize {
    y * self.w + x
  }

  pub fn is_wood(&self, index: usize) -> bool {
    self.container[index] == 0
  }
}