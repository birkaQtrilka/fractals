//! GPU mesh: one VAO/VBO/EBO, split into submeshes (one per material).
use std::os::raw::c_void;

use gl33::global_loader::*;
use gl33::*;

use super::obj::{ObjData, Vertex};
use crate::learn_opengl::{buffer_data, Buffer, BufferType, VertexArray};

pub struct SubMesh {
  pub material_name: String,
  pub first_index: u32,
  pub index_count: u32,
}

pub struct Mesh {
  vao: VertexArray,
  vbo: Buffer,
  ebo: Buffer,
  pub submeshes: Vec<SubMesh>,
  pub bounds_min: [f32; 3],
  pub bounds_max: [f32; 3],
}

fn as_bytes<T>(s: &[T]) -> &[u8] {
  // SAFETY: only used with #[repr(C)] plain-old-data (Vertex, u32).
  unsafe { std::slice::from_raw_parts(s.as_ptr() as *const u8, std::mem::size_of_val(s)) }
}

impl Mesh {
  pub fn upload(data: &ObjData) -> Self {
    let vao = VertexArray::new().expect("Couldn't create VAO");
    vao.bind();
    let vbo = Buffer::new().expect("Couldn't create VBO");
    vbo.bind(BufferType::Array);
    buffer_data(BufferType::Array, as_bytes(&data.vertices), GL_STATIC_DRAW);
    let ebo = Buffer::new().expect("Couldn't create EBO");
    ebo.bind(BufferType::ElementArray); // stays attached to the VAO
    buffer_data(BufferType::ElementArray, as_bytes(&data.indices), GL_STATIC_DRAW);

    let stride = std::mem::size_of::<Vertex>() as i32;
    let attribs: [(u32, i32, usize); 4] = [
      (0, 3, std::mem::offset_of!(Vertex, pos)),
      (1, 3, std::mem::offset_of!(Vertex, normal)),
      (2, 2, std::mem::offset_of!(Vertex, uv)),
      (3, 4, std::mem::offset_of!(Vertex, tangent)),
    ];
    unsafe {
      for (loc, size, off) in attribs {
        glVertexAttribPointer(loc, size, GL_FLOAT, 0, stride, off as *const c_void);
        glEnableVertexAttribArray(loc);
      }
    }
    VertexArray::clear_binding();

    let mut bmin = [f32::MAX; 3];
    let mut bmax = [f32::MIN; 3];
    for v in &data.vertices {
      for i in 0..3 {
        bmin[i] = bmin[i].min(v.pos[i]);
        bmax[i] = bmax[i].max(v.pos[i]);
      }
    }

    Self {
      vao,
      vbo,
      ebo,
      submeshes: data
        .submeshes
        .iter()
        .map(|s| SubMesh {
          material_name: s.material.clone(),
          first_index: s.first_index,
          index_count: s.index_count,
        })
        .collect(),
      bounds_min: bmin,
      bounds_max: bmax,
    }
  }

  pub fn bind(&self) {
    self.vao.bind();
  }

  pub fn draw_submesh(&self, sm: &SubMesh) {
    unsafe {
      glDrawElements(
        GL_TRIANGLES,
        sm.index_count as i32,
        GL_UNSIGNED_INT,
        (sm.first_index as usize * std::mem::size_of::<u32>()) as *const c_void,
      );
    }
  }
}

impl Drop for Mesh {
  fn drop(&mut self) {
    unsafe {
      glDeleteVertexArrays(1, &self.vao.0);
      glDeleteBuffers(1, &self.vbo.0);
      glDeleteBuffers(1, &self.ebo.0);
    }
  }
}
