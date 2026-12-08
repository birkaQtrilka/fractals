
use queues::IsQueue;
use queues::Queue;
use rand;

pub struct Grid {
  pub w: usize,
  pub h: usize,
  pub container: Vec<u8>,
  pub burning: Queue<usize>
}

impl Grid {
  pub fn new(
    w: usize,
    h: usize,
  ) -> Grid {
    
    let size: usize = w * h;
    let mut container = vec![0; size];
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
    
    Grid {
      w,
      h,
      container,
      burning: Queue::new(),
    }
  }

  fn ease(t: f32) -> f32 {
    return t;
  }

  fn dist(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    ((x1-x2).powf(2.0) + (y1-y2).powf(2.0)).sqrt()
  } 

  pub fn spread_fire(&mut self) {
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
  }

  fn to_flat_arr_index(&self, x: usize, y: usize) -> usize {
    y * self.w + x
  }

  pub fn is_wood(&self, index: usize) -> bool {
    self.container[index] == 0
  }

}