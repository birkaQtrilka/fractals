#version 430 core
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_uv;
layout(location = 3) in vec4 a_tangent;   // xyz tangent, w bitangent sign

uniform mat4 model;
uniform mat4 view_proj;

out vec3 v_pos;
out vec3 v_normal;
out vec4 v_tangent;
out vec2 v_uv;

void main() {
  vec4 wp = model * vec4(a_pos, 1.0);
  mat3 m3 = mat3(model);
  v_pos     = wp.xyz;
  v_normal  = normalize(transpose(inverse(m3)) * a_normal);   // correct for non-uniform scale
  v_tangent = vec4(normalize(m3 * a_tangent.xyz), a_tangent.w);
  v_uv      = a_uv;
  gl_Position = view_proj * wp;
}
