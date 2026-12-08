// use crate::gradient::grid::Grid;
// use crate::{learn_opengl::ShaderProgram, program::Updater};

// use std::cell::RefCell;
// use std::ffi::c_void;
// use std::fs;
// use std::rc::Rc;
// use ogl33::GL_CLAMP_TO_EDGE;
// use ogl33::GL_NEAREST;
// use ogl33::GL_R8;
// use ogl33::GL_RED;
// use ogl33::GL_TEXTURE_2D;
// use ogl33::GL_TEXTURE_MAG_FILTER;
// use ogl33::GL_TEXTURE_MIN_FILTER;
// use ogl33::GL_TEXTURE_WRAP_S;
// use ogl33::GL_TEXTURE_WRAP_T;
// use ogl33::GL_TEXTURE0;
// use ogl33::GL_UNPACK_ALIGNMENT;
// use ogl33::GL_UNSIGNED_BYTE;
// use ogl33::GLint;
// use ogl33::GLuint;
// use ogl33::glActiveTexture;
// use ogl33::glBindTexture;
// use ogl33::glGenTextures;
// use ogl33::glPixelStorei;
// use ogl33::glTexImage2D;
// use ogl33::glTexParameteri;
// use ogl33::glTexSubImage2D;
// use ogl33::glUniform1i;
// use ogl33::glUniform2f;

// struct GridRenderer {
//   pub program: ShaderProgram,
//   texture: GLuint,
//   grid: Rc<RefCell<Grid>>,

// }

// impl GridRenderer {
//   pub fn new(
    
//   ) -> GridRenderer {
//     let vert_shader = fs::read_to_string("assets/shaders/screen_uv.vs")
//       .expect("Failed to read vertex shader file");
//     let frag_shader = fs::read_to_string("assets/shaders/grid.fs")
//       .expect("Failed to read fragment shader file");
//     let program = ShaderProgram::from_vert_frag(&vert_shader, &frag_shader)
//       .unwrap_or_else(|e| panic!("couldn't create program: {}", e));
//     program.use_program();

//     let mut texture= 0;
//     unsafe {
//       glGenTextures(1, &mut texture);
//       glBindTexture(GL_TEXTURE_2D, texture);
//       glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST as GLint);
//       glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST as GLint);
//       glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as GLint);
//       glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as GLint);

//       glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
//       glTexImage2D(
//         GL_TEXTURE_2D,
//         0,
//         GL_R8 as GLint,
//         w as i32,
//         h as i32,
//         0,
//         GL_RED,
//         GL_UNSIGNED_BYTE,
//         std::ptr::null()
//       );
//     }

//     ()
//   }

//   pub fn update_container(&self) {
//      unsafe {
//       glBindTexture(GL_TEXTURE_2D, self.texture);
//       glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
//       glTexSubImage2D(
//         GL_TEXTURE_2D,
//         0,
//         0, 0,
//         self.w as i32,
//         self.h as i32,
//         GL_RED,
//         GL_UNSIGNED_BYTE,
//         self.container.as_ptr() as *const c_void,
//       );
//     }
//   }

//    fn update(&mut self, ctx: &crate::Context) {
//     unsafe {
//       glActiveTexture(GL_TEXTURE0);              // pick texture unit 0
//       glBindTexture(GL_TEXTURE_2D, self.texture);
//       glUniform1i(self.program.get_unif_location("grid"), 0);
//       glUniform1i(self.program.get_unif_location("width"),self.w as i32);
//       glUniform1i(self.program.get_unif_location("height"), self.h as i32);
//       glUniform2f(self.program.get_unif_location("grid_size"), self.render_size_x, self.render_size_y);
//       glUniform2f(self.program.get_unif_location("offset"),self.mover.pos.0 as f32, self.mover.pos.1 as f32);
//       glUniform2f(self.program.get_unif_location("scaling"),self.mover.zoom as f32, self.mover.zoom as f32);
//     }
//   }
// }