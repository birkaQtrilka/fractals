use std::ops::Range;

pub fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
  (a.0 - b.0).hypot(a.1 - b.1)
}

/// 1.0 at the centre, 0.0 at `radius` and beyond.
pub fn linear_falloff(distance: f32, radius: f32) -> f32 {
  if distance < radius { 1.0 - distance / radius } else { 0.0 }
}

/// Cells covered by a brush along one axis (centre and radius in cell units).
pub fn brush_range(center: f32, radius: f32, limit: usize) -> Range<usize> {
  let min = (center - radius).floor().max(0.0) as usize;
  let max = ((center + radius).ceil().max(0.0) as usize).min(limit);
  min.min(max)..max
}

/// Log-scale remap of `val` from [in_min, in_max] to [out_a, out_b]. `in_min` must be > 0.
pub fn log_map_range(val: f64, in_min: f64, in_max: f64, out_a: u32, out_b: u32) -> u32 {
  let t = ((val.max(in_min).log10() - in_min.log10()) / (in_max.log10() - in_min.log10()))
    .clamp(0.0, 1.0);
  (out_a as f64 + (out_b as f64 - out_a as f64) * t).round() as u32
}