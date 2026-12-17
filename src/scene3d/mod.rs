//! Mesh / texture / material architecture.
//!
//! CPU side (no GL, unit-testable):   obj.rs (OBJ parser), material.rs (MTL parser)
//! GPU side:                          texture.rs, mesh.rs, material.rs (Material)
//! Ownership + caching:               assets.rs  (AssetManager)
//! Placement:                         object.rs  (Transform, Model, SceneObject, SceneDesc json)
//! Rendering:                         geometry_pass.rs (G-buffer the raymarcher consumes)
pub mod assets;
pub mod geometry_pass;
pub mod material;
pub mod math;
pub mod mesh;
pub mod obj;
pub mod object;
pub mod texture;
