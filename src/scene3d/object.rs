//! Placement of models in the world, plus the JSON scene description.
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use super::material::Material;
use super::math::{self, Mat4};
use super::mesh::Mesh;

/// A mesh plus one material per submesh (`materials[i]` belongs to `mesh.submeshes[i]`).
pub struct Model {
  pub path: String,
  pub mesh: Rc<Mesh>,
  pub materials: Vec<Rc<Material>>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Transform {
  pub position: [f32; 3],
  /// Euler angles in degrees, applied as Y * X * Z.
  pub rotation_deg: [f32; 3],
  pub scale: [f32; 3],
}

impl Default for Transform {
  fn default() -> Self {
    Self { position: [0.0; 3], rotation_deg: [0.0; 3], scale: [1.0; 3] }
  }
}

impl Transform {
  pub fn matrix(&self) -> Mat4 {
    let r = math::mul(
      &math::rot_y(self.rotation_deg[1].to_radians()),
      &math::mul(
        &math::rot_x(self.rotation_deg[0].to_radians()),
        &math::rot_z(self.rotation_deg[2].to_radians()),
      ),
    );
    math::mul(&math::translation(self.position), &math::mul(&r, &math::scaling(self.scale)))
  }
}

pub struct SceneObject {
  pub name: String,
  pub model: Rc<Model>,
  pub transform: Transform,
  pub visible: bool,
}

/// One entry of assets/disco_scene.json.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectDesc {
  pub name: String,
  /// Path to the .obj file (its .mtl and textures are resolved relative to it).
  pub model: String,
  #[serde(flatten)]
  pub transform: Transform,
  pub visible: bool,
}

impl Default for ObjectDesc {
  fn default() -> Self {
    Self {
      name: String::new(),
      model: String::new(),
      transform: Transform::default(),
      visible: true,
    }
  }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneDesc {
  pub objects: Vec<ObjectDesc>,
}
