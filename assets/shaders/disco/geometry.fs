#version 430 core
in vec3 v_pos;
in vec3 v_normal;
in vec4 v_tangent;
in vec2 v_uv;

layout(location = 0) out vec4 o_albedo;    // rgb albedo, a metallic
layout(location = 1) out vec4 o_normal;    // xyz world normal, a roughness
layout(location = 2) out vec4 o_emissive;  // rgb emissive

uniform sampler2D albedo_tex;     // unit 0 (sRGB -> sampled as linear)
uniform sampler2D normal_tex;     // unit 1
uniform sampler2D emissive_tex;   // unit 2

uniform vec3  albedo;
uniform float metallic;
uniform float roughness;
uniform vec3  emissive;
uniform vec2  uv_scale;
uniform vec3  cam_pos;

void main() {
  vec2 uv = v_uv * uv_scale;
  vec4 tex = texture(albedo_tex, uv);
  if (tex.a < 0.5) discard;                         // alpha cut-out

  vec3 N = normalize(v_normal);
  vec3 T = normalize(v_tangent.xyz);
  // Two-sided: always shade the side that faces the camera.
  if (dot(N, cam_pos - v_pos) < 0.0) N = -N;
  T = normalize(T - N * dot(N, T));
  vec3 B = cross(N, T) * v_tangent.w;

  vec3 nm = texture(normal_tex, uv).xyz * 2.0 - 1.0;
  N = normalize(mat3(T, B, N) * nm);

  o_albedo   = vec4(albedo * tex.rgb, clamp(metallic, 0.0, 1.0));
  o_normal   = vec4(N, clamp(roughness, 0.0, 1.0));
  o_emissive = vec4(emissive * texture(emissive_tex, uv).rgb, 1.0);
}
