//! GPU 2D textures. Shared through `Rc` (see assets.rs); deleted on drop.
use std::os::raw::c_void;

use gl33::global_loader::*;
use gl33::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorSpace {
  /// Colour data authored in sRGB (albedo, emissive): the GPU linearises on sampling.
  Srgb,
  /// Raw data (normal maps, masks).
  Linear,
}

pub struct Texture2D {
  pub id: u32,
  pub width: i32,
  pub height: i32,
}

pub fn texture_unit(unit: u32) -> TextureUnit {
  GLenum(GL_TEXTURE0.0 + unit)
}

impl Texture2D {
  /// Loads any format the `image` crate supports. Flipped vertically so that
  /// OBJ's bottom-left UV origin matches.
  pub fn from_file(path: &str, cs: ColorSpace) -> Result<Self, String> {
    let img = image::open(path)
      .map_err(|e| format!("Failed to load texture {path}: {e}"))?
      .flipv()
      .into_rgba8();
    let (w, h) = img.dimensions();
    Ok(Self::from_rgba8(w as i32, h as i32, img.as_raw(), cs))
  }

  pub fn solid(rgba: [u8; 4], cs: ColorSpace) -> Self {
    Self::from_rgba8(1, 1, &rgba, cs)
  }

  pub fn from_rgba8(width: i32, height: i32, data: &[u8], cs: ColorSpace) -> Self {
    assert_eq!(data.len(), (width * height * 4) as usize, "texture data size mismatch");
    let internal = match cs {
      ColorSpace::Srgb => GL_SRGB8_ALPHA8,
      ColorSpace::Linear => GL_RGBA8,
    };
    let mut id = 0;
    let mut prev = 0;
    unsafe {
      glGetIntegerv(GL_TEXTURE_BINDING_2D, &mut prev);
      glGenTextures(1, &mut id);
      glBindTexture(GL_TEXTURE_2D, id);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT.0 as i32);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT.0 as i32);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR.0 as i32);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR.0 as i32);
      glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
      glTexImage2D(
        GL_TEXTURE_2D, 0, internal.0 as i32, width, height, 0,
        GL_RGBA, GL_UNSIGNED_BYTE, data.as_ptr() as *const c_void,
      );
      glGenerateMipmap(GL_TEXTURE_2D);
      glBindTexture(GL_TEXTURE_2D, prev as u32);
    }
    Self { id, width, height }
  }

  pub fn bind(&self, unit: u32) {
    unsafe {
      glActiveTexture(texture_unit(unit));
      glBindTexture(GL_TEXTURE_2D, self.id);
    }
  }
}

impl Drop for Texture2D {
  fn drop(&mut self) {
    unsafe { glDeleteTextures(1, &self.id) };
  }
}
