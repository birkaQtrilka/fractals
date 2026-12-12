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

uniform float glitch_pos;
uniform float glitch_width;
uniform float glitch_strength;

const float PI = 3.14159265359;

vec2 apply_glitch_band(vec2 uv, out float band_mask) {
  band_mask = 0.0;
  if (glitch_strength <= 0.001) return uv;

  // Soft vertical band with slightly jagged top/bottom edges
  float t_step = floor(time * 42.0);
  float edge_jitter = (fract(sin(floor(uv.y * 220.0) * 91.7 + t_step * 17.3) * 43758.5453) - 0.5) * 0.015;
  float dist = abs(uv.y - glitch_pos + edge_jitter);
  band_mask = smoothstep(glitch_width, 0.0, dist);

  // Mix coarse chunks + fine scanline teeth for a jagged tear
  float row_coarse = floor(uv.y * 110.0);
  float row_fine   = floor(uv.y * 340.0);
  float n_coarse   = fract(sin(row_coarse * 127.1 + t_step * 311.7) * 43758.5453) * 2.0 - 1.0;
  float n_fine     = fract(sin(row_fine   * 269.5 + t_step * 183.3) * 24634.6345) * 2.0 - 1.0;
  float wave       = sin(uv.y * 80.0 + time * 35.0) * 0.3;

  float teeth = (n_coarse * 0.6 + n_fine * 0.4 + wave) * (band_mask * band_mask);
  uv.x += teeth * 0.055 * glitch_strength;
  return uv;
}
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
  float glitch_band = 0.0;
  uv = apply_glitch_band(uv, glitch_band);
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

  col += glitch_band * 0.12 * glitch_strength;

  FragColor = vec4(col * mask, 1.0);
}