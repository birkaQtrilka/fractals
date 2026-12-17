//! Materials: `MaterialDesc` is what a .mtl file says (CPU only, parsed here);
//! `Material` is the resolved GPU-ready version holding shared textures.
//!
//! Supported .mtl keys: newmtl, Kd (albedo), Ke (emissive), Pm (metallic), Pr (roughness),
//! Ns (fallback roughness = sqrt(2 / (Ns + 2))), map_Kd, map_Ke, and map_Bump / bump / norm
//! (tangent-space normal map). For map statements the LAST token is the file name, so
//! options (-bm, -s, ...) are skipped but file names with spaces are not supported.
use std::rc::Rc;

use super::texture::Texture2D;

#[derive(Clone, Debug)]
pub struct MaterialDesc {
  pub name: String,
  pub albedo: [f32; 3],
  pub metallic: f32,
  pub roughness: f32,
  pub emissive: [f32; 3],
  pub albedo_map: Option<String>,
  pub normal_map: Option<String>,
  pub emissive_map: Option<String>,
}

impl MaterialDesc {
  pub fn new(name: &str) -> Self {
    Self {
      name: name.to_string(),
      albedo: [0.8; 3],
      metallic: 0.0,
      roughness: 0.8,
      emissive: [0.0; 3],
      albedo_map: None,
      normal_map: None,
      emissive_map: None,
    }
  }
}

pub fn parse_mtl(src: &str) -> Vec<MaterialDesc> {
  let mut out: Vec<MaterialDesc> = vec![];
  let rgb = |p: &[&str]| -> Option<[f32; 3]> {
    if p.len() < 3 { return None; }
    Some([p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?])
  };
  let mut pr_set = false;

  for raw in src.lines() {
    let line = raw.split('#').next().unwrap_or("").trim();
    let mut it = line.split_whitespace();
    let Some(key) = it.next() else { continue };
    let p: Vec<&str> = it.collect();
    if key == "newmtl" {
      out.push(MaterialDesc::new(&p.join(" ")));
      pr_set = false;
      continue;
    }
    let Some(m) = out.last_mut() else { continue };
    let num = || p.first().and_then(|s| s.parse::<f32>().ok());
    let file = || p.last().map(|s| s.replace('\\', "/"));
    match key {
      "Kd" => if let Some(c) = rgb(&p) { m.albedo = c },
      "Ke" => if let Some(c) = rgb(&p) { m.emissive = c },
      "Pm" => if let Some(v) = num() { m.metallic = v.clamp(0.0, 1.0) },
      "Pr" => if let Some(v) = num() { m.roughness = v.clamp(0.0, 1.0); pr_set = true },
      "Ns" => if let Some(v) = num() {
        if !pr_set { m.roughness = (2.0 / (v.max(0.0) + 2.0)).sqrt().clamp(0.0, 1.0); }
      },
      "map_Kd" => m.albedo_map = file(),
      "map_Ke" => m.emissive_map = file(),
      "map_Bump" | "map_bump" | "bump" | "norm" => m.normal_map = file(),
      _ => {}
    }
  }
  out
}

/// Resolved material. Missing textures are replaced by 1x1 fallbacks so the shader
/// never needs to branch on "has texture".
pub struct Material {
  pub name: String,
  pub albedo: [f32; 3],
  pub metallic: f32,
  pub roughness: f32,
  pub emissive: [f32; 3],
  pub uv_scale: [f32; 2],
  pub albedo_tex: Rc<Texture2D>,
  pub normal_tex: Rc<Texture2D>,
  pub emissive_tex: Rc<Texture2D>,
}
