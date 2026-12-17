//! Owns and caches everything loaded from disk: textures, materials, models.
//! Same path loaded twice = same `Rc`. Failures are logged and replaced by fallbacks, so a
//! typo in a path never takes the whole scene down.
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::rc::Rc;

use super::material::{parse_mtl, Material, MaterialDesc};
use super::mesh::Mesh;
use super::obj::{self, DEFAULT_MATERIAL};
use super::object::{Model, SceneDesc, SceneObject};
use super::texture::{ColorSpace, Texture2D};

#[derive(Clone, Copy)]
pub enum Fallback {
  White,
  FlatNormal,
  Black,
}

pub struct AssetManager {
  textures: HashMap<(String, ColorSpace), Rc<Texture2D>>,
  models: HashMap<String, Rc<Model>>,
  white: Rc<Texture2D>,
  flat_normal: Rc<Texture2D>,
  black: Rc<Texture2D>,
  default_material: Rc<Material>,
}

impl AssetManager {
  /// Needs a current GL context (creates the 1x1 fallback textures).
  pub fn new() -> Self {
    let white = Rc::new(Texture2D::solid([255, 255, 255, 255], ColorSpace::Linear));
    let flat_normal = Rc::new(Texture2D::solid([128, 128, 255, 255], ColorSpace::Linear));
    let black = Rc::new(Texture2D::solid([0, 0, 0, 255], ColorSpace::Linear));
    let default_material = Rc::new(Material {
      name: DEFAULT_MATERIAL.to_string(),
      albedo: [0.8; 3],
      metallic: 0.0,
      roughness: 0.8,
      emissive: [0.0; 3],
      uv_scale: [1.0; 2],
      albedo_tex: white.clone(),
      normal_tex: flat_normal.clone(),
      emissive_tex: black.clone(),
    });
    Self {
      textures: HashMap::new(),
      models: HashMap::new(),
      white,
      flat_normal,
      black,
      default_material,
    }
  }

  fn fallback(&self, f: Fallback) -> Rc<Texture2D> {
    match f {
      Fallback::White => self.white.clone(),
      Fallback::FlatNormal => self.flat_normal.clone(),
      Fallback::Black => self.black.clone(),
    }
  }

  /// Drops the caches (live objects keep what they hold). Used for hot reload.
  pub fn clear_cache(&mut self) {
    self.textures.clear();
    self.models.clear();
  }

  pub fn texture(&mut self, path: &str, cs: ColorSpace, fallback: Fallback) -> Rc<Texture2D> {
    let key = (path.to_string(), cs);
    if let Some(t) = self.textures.get(&key) {
      return t.clone();
    }
    match Texture2D::from_file(path, cs) {
      Ok(t) => {
        let t = Rc::new(t);
        self.textures.insert(key, t.clone());
        t
      }
      Err(e) => {
        eprintln!("{e} (using fallback)");
        self.fallback(fallback)
      }
    }
  }

  fn build_material(&mut self, d: &MaterialDesc, dir: &Path) -> Rc<Material> {
    let resolve = |rel: &str| dir.join(rel).to_string_lossy().replace('\\', "/");
    let albedo_tex = match &d.albedo_map {
      Some(p) => self.texture(&resolve(p), ColorSpace::Srgb, Fallback::White),
      None => self.white.clone(),
    };
    let normal_tex = match &d.normal_map {
      Some(p) => self.texture(&resolve(p), ColorSpace::Linear, Fallback::FlatNormal),
      None => self.flat_normal.clone(),
    };
    let emissive_tex = match &d.emissive_map {
      // Emissive is a multiplier on `emissive`; with a map and Ke == 0, default Ke to 1.
      Some(p) => self.texture(&resolve(p), ColorSpace::Srgb, Fallback::White),
      None => self.white.clone(),
    };
    let emissive = if d.emissive_map.is_some() && d.emissive == [0.0; 3] { [1.0; 3] } else { d.emissive };
    // Without an emissive map the white texture would make Ke pass through unchanged: fine.
    // With Ke == 0 and no map the product is 0: fine.
    Rc::new(Material {
      name: d.name.clone(),
      albedo: d.albedo,
      metallic: d.metallic,
      roughness: d.roughness,
      emissive,
      uv_scale: [1.0; 2],
      albedo_tex,
      normal_tex,
      emissive_tex,
    })
  }

  pub fn load_model(&mut self, path: &str) -> Result<Rc<Model>, String> {
    if let Some(m) = self.models.get(path) {
      return Ok(m.clone());
    }
    let src = fs::read_to_string(path).map_err(|e| format!("Failed to read {path}: {e}"))?;
    let data = obj::parse(&src).map_err(|e| format!("{path}: {e}"))?;
    let dir = Path::new(path).parent().unwrap_or(Path::new("")).to_path_buf();

    let mut mats: HashMap<String, Rc<Material>> = HashMap::new();
    for lib in &data.mtl_libs {
      let mtl_path = dir.join(lib.replace('\\', "/"));
      match fs::read_to_string(&mtl_path) {
        Ok(text) => {
          let mtl_dir = mtl_path.parent().unwrap_or(Path::new("")).to_path_buf();
          for d in parse_mtl(&text) {
            let m = self.build_material(&d, &mtl_dir);
            mats.insert(d.name.clone(), m);
          }
        }
        Err(e) => eprintln!("Failed to read {}: {e}", mtl_path.display()),
      }
    }

    let materials: Vec<Rc<Material>> = data
      .submeshes
      .iter()
      .map(|s| match mats.get(&s.material) {
        Some(m) => m.clone(),
        None => {
          if s.material != DEFAULT_MATERIAL {
            eprintln!("{path}: material '{}' not found (using default)", s.material);
          }
          self.default_material.clone()
        }
      })
      .collect();

    let model = Rc::new(Model { path: path.to_string(), mesh: Rc::new(Mesh::upload(&data)), materials });
    self.models.insert(path.to_string(), model.clone());
    Ok(model)
  }

  pub fn build_scene(&mut self, desc: &SceneDesc) -> Vec<SceneObject> {
    let mut out = vec![];
    for o in &desc.objects {
      match self.load_model(&o.model) {
        Ok(model) => out.push(SceneObject {
          name: o.name.clone(),
          model,
          transform: o.transform,
          visible: o.visible,
        }),
        Err(e) => eprintln!("{e}"),
      }
    }
    out
  }
}
