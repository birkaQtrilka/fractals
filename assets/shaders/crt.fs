#version 430 core
// Retro CRT post-process: barrel distortion, scanlines, RGB phosphor mask,
// chromatic aberration, glow, vignette, flicker and grain.
// Uses gl_FragCoord instead of a varying, so it works with any fullscreen vertex shader.

out vec4 FragColor;

uniform sampler2D scene;
uniform vec2  resolution;   // physical pixels
uniform float time;

uniform float curvature;
uniform float scanline_intensity;
uniform float scanline_size;
uniform float mask_strength;
uniform float aberration;
uniform float glow;
uniform float vignette;
uniform float flicker;
uniform float noise_amount;
uniform float brightness;
uniform float mono;
uniform vec3  tint;

const float PI = 3.14159265359;

// Barrel distortion. Keep in sync with CrtEffect::warp_uv in crt.rs.
vec2 warp(vec2 uv) {
  vec2 p = uv * 2.0 - 1.0;
  vec2 offset = abs(p.yx) * curvature;
  p += p * offset * offset;
  return p * 0.5 + 0.5;
}

float hash(vec2 p) {
  return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453);
}

// Red and blue are sampled slightly apart, more so towards the edges.
vec3 sample_scene(vec2 uv) {
  vec2 off = (uv - 0.5) * aberration;
  return vec3(
    texture(scene, uv + off).r,
    texture(scene, uv).g,
    texture(scene, uv - off).b
  );
}

void main() {
  vec2 screen_uv = gl_FragCoord.xy / resolution;
  vec2 uv = warp(screen_uv);

  // Black outside the curved screen, with a slightly soft edge.
  vec2 inside = smoothstep(vec2(0.0), vec2(0.004), uv)
              * smoothstep(vec2(0.0), vec2(0.004), 1.0 - uv);
  float mask = inside.x * inside.y;
  if (mask <= 0.0) {
    FragColor = vec4(0.0, 0.0, 0.0, 1.0);
    return;
  }

  vec3 col = sample_scene(uv);

  // Cheap glow: ring of 8 taps added back on top.
  if (glow > 0.0) {
    vec2 px = 4.0 / resolution;
    vec3 blur = vec3(0.0);
    for (int i = 0; i < 8; i++) {
      float a = float(i) * (PI / 4.0);
      blur += texture(scene, uv + vec2(cos(a), sin(a)) * px).rgb;
    }
    col += glow * blur / 8.0;
  }

  // Monochrome / phosphor tint (set mono = 1 for green or amber terminal).
  float luma = dot(col, vec3(0.299, 0.587, 0.114));
  col = mix(col, vec3(luma), mono) * tint;

  // Horizontal scanlines (computed on the curved coords so they bow with the tube).
  float line = 0.5 + 0.5 * sin(uv.y * resolution.y * 2.0 * PI / scanline_size);
  col *= mix(1.0, line, scanline_intensity);

  // RGB phosphor stripes, one colour channel favoured per pixel column.
  int c = int(gl_FragCoord.x) % 3;
  vec3 stripe = vec3(1.0 - mask_strength);
  stripe[c] = 1.0;
  col *= stripe;

  col *= brightness;

  // Vignette
  float vig = clamp(16.0 * uv.x * uv.y * (1.0 - uv.x) * (1.0 - uv.y), 0.0, 1.0);
  col *= pow(vig, vignette);

  // Flicker + grain
  col *= 1.0 + flicker * sin(time * 110.0);
  col += (hash(gl_FragCoord.xy + fract(time) * 100.0) - 0.5) * noise_amount;

  FragColor = vec4(col * mask, 1.0);
}