#version 430 core
// Volumetric spotlights + faceted mirror disco ball inside a rectangular room.
//
// The same file is compiled twice by the host:
//
//  * PASS_VOLUME defined  -> low-resolution pass. Marches the haze along every camera ray
//                            (ignoring the ball, stopping at the room walls) and writes
//                            rgb = in-scattered light, a = transmittance. This is the
//                            expensive part.
//  * PASS_VOLUME undefined -> full-resolution composite pass. Pixels that hit the ball are
//                            marched at full res (they need the exact ray length) and shaded;
//                            every other pixel shades the room surface it sees and samples
//                            the low-res haze.
//
//  * Spotlights scatter light in haze (Henyey-Greenstein phase, animated dust noise,
//    the ball casts a soft shadow into the beams).
//  * The ball is made of rows of flat square mirror tiles. Each tile reflects the view
//    ray, the reflection is marched through the haze too, and lamps glint in the tiles.
//  * Every lit tile also throws a thin reflected beam into the haze (the "sparkle rays"),
//    which now also lands on the floor / walls as sparkle dots.
//  * The room is an axis-aligned box (room_min .. room_max): checkered floor, panelled
//    walls, dark ceiling. Camera and lamps should be inside it.
//
// The ball sits at the world origin and spins around the Y (yaw) axis.

out vec4 FragColor;

// ---------------------------------------------------------------- tuning
#define MAX_LIGHTS     8
#define STEPS          32    // volumetric steps along the camera ray
#define REFLECT_STEPS  12    // volumetric steps along a tile's reflected ray
#define USE_NOISE_TEX

const float PI      = 3.14159265359;
const float TAU     = 6.28318530718;
const float HALF_PI = 1.57079632679;

// ---------------------------------------------------------------- uniforms
struct Light {
  vec3  pos;
  vec3  dir;          // normalized, light -> target
  vec3  color;
  float intensity;
  float cos_inner;    // full-brightness cone edge
  float cos_outer;    // cone fades to zero here
  float falloff;      // 1 / (1 + falloff * d^2)
  float beam_start_radius; // radius of the beam where it leaves the lamp, in world units
  vec3  inc;          // normalized light -> ball centre   (precomputed on the CPU)
  int   hits_ball;    // 1 if the cone can reach the ball  (precomputed on the CPU)
};
uniform Light lights[MAX_LIGHTS];
uniform int   num_lights;

#ifdef USE_NOISE_TEX
uniform sampler3D noise_tex;
#endif

#ifdef PASS_VOLUME
uniform vec2  target_size;    // size of the low-res target in pixels
#else
uniform sampler2D vol_tex;    // low-res haze from the volume pass
#endif

uniform vec2  resolution;     // full-res physical pixels
uniform float time;

uniform vec3  cam_pos;
uniform vec3  cam_target;
uniform float fov;            // vertical, degrees

uniform float ball_radius;
uniform float ball_yaw;       // radians
uniform int   tile_rows;      // rows of tiles from pole to pole
uniform float grout;          // gap between tiles (radians of arc)
uniform float tile_tilt;      // random per-tile misalignment

uniform float haze_density;
uniform float haze_noise;     // 0 = uniform haze, 1 = strongly clumped dust
uniform float haze_extinction;// how strongly haze hides what is behind it (1 = physical-ish)
uniform float haze_ambient;   // faint glow of the mist itself, so it shows outside the beams
uniform float phase_g;        // -1..1, forward scattering
uniform float volume_radius;  // haze is simulated inside this sphere (must cover the room)
uniform float beam_gain;      // brightness of the rays reflected by the tiles (0 = off)
uniform float beam_spread;    // how fast reflected rays widen with distance
uniform float exposure;

uniform vec3  room_min;       // room box, world units (camera + lamps should be inside)
uniform vec3  room_max;

// Rasterised .obj geometry (from the geometry pass).
uniform sampler2D g_depth;      // hardware depth, 1.0 = nothing
uniform float cam_near;
uniform float cam_far;
uniform int   procedural_room;  // 1 = analytic box room where no geometry covers the pixel
#ifndef PASS_VOLUME
uniform sampler2D g_albedo;     // rgb albedo, a metallic
uniform sampler2D g_normal;     // xyz world normal, a roughness
uniform sampler2D g_emissive;   // rgb emissive
#endif

// Spotlight cone with a virtual apex pushed back behind the lamp.
// Each light's beam_start_radius sets the beam radius at the lamp plane,
// so increasing it moves the virtual apex farther behind the lamp.
float spot_cone(Light L, vec3 p) {
  if (dot(p - L.pos, L.dir) <= 0.0) return 0.0;          // nothing behind the lens
  float s = sqrt(max(1.0 - L.cos_outer * L.cos_outer, 1e-6));
  float start_radius = max(L.beam_start_radius, 0.0);
  vec3  apex = L.pos - L.dir * (start_radius * L.cos_outer / s);
  vec3  v    = normalize(p - apex);
  return smoothstep(L.cos_outer, L.cos_inner, dot(v, L.dir));
}

// ---------------------------------------------------------------- utils
float hash13(vec3 p3) {
  p3 = fract(p3 * 0.1031);
  p3 += dot(p3, p3.zyx + 31.32);
  return fract((p3.x + p3.y) * p3.z);
}

vec3 hash32(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
  p3 += dot(p3, p3.yxz + 33.33);
  return fract((p3.xxy + p3.yzz) * p3.zyx);
}

// Interleaved gradient noise: cheap per-pixel jitter to hide step banding.
float ign(vec2 p) {
  return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715))));
}

float vnoise(vec3 p) {
  vec3 i = floor(p);
  vec3 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(
    mix(mix(hash13(i),                  hash13(i + vec3(1, 0, 0)), f.x),
        mix(hash13(i + vec3(0, 1, 0)),  hash13(i + vec3(1, 1, 0)), f.x), f.y),
    mix(mix(hash13(i + vec3(0, 0, 1)),  hash13(i + vec3(1, 0, 1)), f.x),
        mix(hash13(i + vec3(0, 1, 1)),  hash13(i + vec3(1, 1, 1)), f.x), f.y),
    f.z);
}

vec3 rot_y_cs(vec3 v, float c, float s) {
  return vec3(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

// Sphere centred on the origin. rd must be normalized. Returns (t_near, t_far) or (-1,-1).
vec2 ray_sphere(vec3 ro, vec3 rd, float r) {
  float b = dot(ro, rd);
  float c = dot(ro, ro) - r * r;
  float h = b * b - c;
  if (h < 0.0) return vec2(-1.0);
  h = sqrt(h);
  return vec2(-b - h, -b + h);
}

// Distance along rd to where a ray leaves the room box, plus the inward-facing wall normal.
float room_exit(vec3 ro, vec3 rd, out vec3 n) {
  vec3 d = vec3(abs(rd.x) < 1e-6 ? 1e-6 : rd.x,
                abs(rd.y) < 1e-6 ? 1e-6 : rd.y,
                abs(rd.z) < 1e-6 ? 1e-6 : rd.z);
  vec3  tf = max((room_min - ro) / d, (room_max - ro) / d);
  float t  = min(tf.x, min(tf.y, tf.z));
  n = vec3(0.0);
  if      (t == tf.x) n.x = -sign(d.x);
  else if (t == tf.y) n.y = -sign(d.y);
  else                n.z = -sign(d.z);
  return max(t, 0.0);
}

// Henyey-Greenstein (without the 1/4pi). Avoids expensive pow(..., 1.5).
float hg(float c, float g) {
  float g2 = g * g;
  float d  = max(1.0 + g2 - 2.0 * g * c, 1e-4);
  return (1.0 - g2) / (d * sqrt(d));
}

vec3 aces(vec3 x) {
  return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

// Camera ray for a full-resolution pixel coordinate.
vec3 camera_dir(vec2 frag, out float pix) {
  vec2  uv    = (frag - 0.5 * resolution) / resolution.y;
  vec3  fwd   = normalize(cam_target - cam_pos);
  vec3  right = normalize(cross(fwd, vec3(0.0, 1.0, 0.0)));
  vec3  up    = cross(right, fwd);
  float f     = 2.0 * tan(radians(fov) * 0.5);
  pix = f / resolution.y;                  // ~radians per pixel
  return normalize(fwd + (uv.x * right + uv.y * up) * f);
}

// Distance along the ray to the rasterised geometry (1e30 = none).
float geometry_t(float d, vec3 rd) {
  if (d >= 1.0) return 1e30;
  float z  = d * 2.0 - 1.0;
  float vz = 2.0 * cam_near * cam_far / (cam_far + cam_near - z * (cam_far - cam_near));
  vec3  fwd = normalize(cam_target - cam_pos);
  return vz / dot(rd, fwd);
}

// ---------------------------------------------------------------- disco ball tiles
struct Tile {
  vec3 center;   // world-space direction of the tile centre (untilted)
  vec3 normal;   // world-space mirror normal (with random tilt)
  vec2 arc;      // offset of the lookup point from the tile centre, radians of arc (u, v)
  vec2 size;     // tile extent in radians of arc (u, v)
};

Tile make_tile_cs(float row, float col, float lat_c, float cl, float dlat,
                  float lon_cell, float cy, float sy) {
  float lon_c = (col + 0.5) * lon_cell - PI;
  vec3  nc    = vec3(cl * cos(lon_c), sin(lat_c), cl * sin(lon_c));
  vec3  rnd   = hash32(vec2(row, col)) - 0.5;
  vec3  nt    = normalize(nc + rnd * tile_tilt);

  Tile t;
  t.center = rot_y_cs(nc, cy, sy);
  t.normal = rot_y_cs(nt, cy, sy);
  t.size   = vec2(lon_cell * cl, dlat);
  t.arc    = vec2(0.0);
  return t;
}

// n_world: unit direction from the ball centre.
Tile get_tile(vec3 n_world) {
  float cy   = cos(ball_yaw), sy = sin(ball_yaw);
  vec3  nl   = rot_y_cs(n_world, cy, -sy);
  float rows = float(tile_rows);
  float dlat = PI / rows;

  float lat   = asin(clamp(nl.y, -1.0, 1.0));
  float lon   = atan(nl.z, nl.x);
  float lat_f = (lat + HALF_PI) / dlat;
  float row   = min(floor(lat_f), rows - 1.0);
  float lat_c = (row + 0.5) * dlat - HALF_PI;
  float cl    = cos(lat_c);

  float cols     = max(3.0, floor(TAU * cl / dlat));
  float lon_cell = TAU / cols;
  float lon_f    = (lon + PI) / lon_cell;
  float col      = min(floor(lon_f), cols - 1.0);

  Tile t = make_tile_cs(row, col, lat_c, cl, dlat, lon_cell, cy, sy);
  t.arc  = vec2((lon_f - col - 0.5) * t.size.x, (lat_f - row - 0.5) * dlat);
  return t;
}

// ---------------------------------------------------------------- light helpers
// Soft shadow of the ball on the segment p -> light position.
float ball_shadow(vec3 p, vec3 lpos) {
  vec3  seg = lpos - p;
  float len = length(seg);
  vec3  dir = seg / len;
  float b   = dot(-p, dir);                 // distance along the segment to closest approach
  if (b <= 0.0 || b >= len) return 1.0;
  float d   = length(p + dir * b);
  float pen = 0.04 + 0.05 * b;              // penumbra widens with distance from the ball
  return smoothstep(ball_radius - pen, ball_radius + pen, d);
}

// Light scattered towards the camera at point p, from one spotlight.
vec3 light_inscatter(Light L, vec3 p, vec3 rd) {
  vec3  v    = p - L.pos;
  float d2   = dot(v, v);
  float d    = sqrt(d2);
  vec3  ld   = v / max(d, 1e-4);
  float cone = spot_cone(L, p);
  if (cone <= 0.0) return vec3(0.0);
  float sh = ball_shadow(p, L.pos);
  if (sh <= 0.0) return vec3(0.0);
  float atten = L.intensity / (1.0 + L.falloff * d2);
  float ph    = hg(dot(ld, -rd), phase_g);
  float fade  = smoothstep(0.0, 0.15, dot(v, L.dir));   // short ramp at the lens
  return L.color * (cone * atten * sh * ph * fade);
}

vec3 eval_tile_beam(Light L, vec3 p, vec3 rd, Tile t, float w0) {
  vec3  tpos = t.center * ball_radius;
  vec3  dl   = tpos - L.pos;
  float d2   = dot(dl, dl);
  vec3  it   = dl * inversesqrt(max(d2, 1e-8));

  float facing = dot(t.normal, -it);
  if (facing <= 0.0) return vec3(0.0);

  float lc = smoothstep(L.cos_outer, L.cos_inner, dot(it, L.dir));
  if (lc <= 0.0) return vec3(0.0);

  vec3  rt = reflect(it, t.normal);
  vec3  v  = p - tpos;
  float tt = dot(v, rt);
  if (tt <= 0.0) return vec3(0.0);

  float w     = w0 + tt * beam_spread;
  float perp2 = dot(v, v) - tt * tt;
  if (perp2 >= w * w) return vec3(0.0);

  float perp  = sqrt(max(perp2, 0.0));
  float prof  = 1.0 - smoothstep(0.3 * w, w, perp);
  float k     = w0 / w;
  float atten = L.intensity / (1.0 + L.falloff * d2);
  float ph    = hg(dot(rt, -rd), phase_g);
  return L.color * (lc * atten * prof * k * k * ph * facing);
}

// Reflected sparkle beams passing through p:
// 1. Solves the continuous sphere reflection point with damped iterations (fixes near-ball shadow gap).
// 2. Sums the 2x2 nearest tile neighborhood (fixes shadow cutouts where tilted beams intersect).
vec3 ball_beam(Light L, vec3 p, vec3 rd, vec3 inc, float cy, float sy) {
  float dist = length(p);
  if (dist < ball_radius * 1.005 || dist > volume_radius) return vec3(0.0);
  vec3 dir = p / dist;

  vec3  hv = dir - inc;
  float hl = length(hv);
  if (hl < 1e-3) return vec3(0.0);
  vec3 n = hv / hl;

  // Continuous damped iteration (no tile snapping during root-finding).
  for (int k = 0; k < 3; k++) {
    vec3  q    = n * ball_radius;
    vec3  pq   = p - q;
    float d_pq = length(pq);
    if (d_pq < 1e-4) break;
    vec3  hv2  = (pq / d_pq) - normalize(q - L.pos);
    float hl2  = length(hv2);
    if (hl2 < 1e-3) break;
    float alpha = clamp(d_pq / (0.15 * ball_radius + d_pq), 0.12, 1.0);
    n = normalize(mix(n, hv2 / hl2, alpha));
  }

  // Single trig conversion to ball-local (lat, lon), then test 2x2 nearest tiles.
  vec3  nl    = rot_y_cs(n, cy, -sy);
  float rows  = float(tile_rows);
  float dlat  = PI / rows;
  float lat   = asin(clamp(nl.y, -1.0, 1.0));
  float lon   = atan(nl.z, nl.x);
  float lat_f = (lat + HALF_PI) / dlat;
  float r0    = min(floor(lat_f), rows - 1.0);
  float dr    = (lat_f - r0 >= 0.5) ? 1.0 : -1.0;
  float w0    = ball_radius * dlat * 0.6;

  vec3 sum = vec3(0.0);
  for (int ir = 0; ir < 2; ir++) {
    float row = r0 + float(ir) * dr;
    if (row < 0.0 || row >= rows) continue;

    float lat_c    = (row + 0.5) * dlat - HALF_PI;
    float cl       = cos(lat_c);
    float cols     = max(3.0, floor(TAU * cl / dlat));
    float lon_cell = TAU / cols;
    float lon_f    = (lon + PI) / lon_cell;
    float c0       = min(floor(lon_f), cols - 1.0);
    float dc       = (lon_f - c0 >= 0.5) ? 1.0 : -1.0;

    for (int ic = 0; ic < 2; ic++) {
      float col = mod(c0 + float(ic) * dc, cols);
      Tile t = make_tile_cs(row, col, lat_c, cl, dlat, lon_cell, cy, sy);
      sum += eval_tile_beam(L, p, rd, t, w0);
    }
  }
  return sum;
}

// ---------------------------------------------------------------- volumetrics
float haze_modulation(vec3 p) {
  // Mist pools near the floor and thins out towards the ceiling.
  float hgt   = clamp((p.y - room_min.y) / max(room_max.y - room_min.y, 1e-3), 0.0, 1.0);
  float layer = mix(1.8, 0.55, hgt);

  if (haze_noise <= 0.001) return layer;
  vec3 q = p * 0.55 + vec3(0.0, -time * 0.04, time * 0.02);
#ifdef USE_NOISE_TEX
  // textureLod: no screen-space derivatives needed inside divergent loops.
  // Two octaves: big drifting banks plus finer wisps.
  float n = 0.65 * textureLod(noise_tex, q * 0.125, 0.0).r
          + 0.35 * textureLod(noise_tex, q * 0.31 + 0.37, 0.0).r;
#else
  float n = 0.65 * vnoise(q) + 0.35 * vnoise(q * 2.5 + 3.7);
#endif
  return layer * max(1.0 + haze_noise * (n - 0.5) * 2.0, 0.0);
}

// Ray-marches the haze between t0 and t1 and returns the accumulated in-scattered light.
vec3 march(vec3 ro, vec3 rd, float t0, float t1, float jitter, int steps,
           bool beams, out float trans) {
  trans = 1.0;
  vec3 acc = vec3(0.0);
  if (t1 <= t0) return acc;

  int   n_lights = min(num_lights, MAX_LIGHTS);
  bool  do_beams = beams && beam_gain > 0.0;
  float cy = cos(ball_yaw);
  float sy = sin(ball_yaw);

  float dt = (t1 - t0) / float(steps);
  for (int i = 0; i < steps; i++) {
    float t    = t0 + (float(i) + jitter) * dt;
    vec3  p    = ro + rd * t;
    float dens = haze_density * haze_modulation(p);

    vec3 s = vec3(0.0);
    for (int l = 0; l < n_lights; l++) {
      s += light_inscatter(lights[l], p, rd);
      if (do_beams && lights[l].hits_ball != 0) {
        s += beam_gain * ball_beam(lights[l], p, rd, lights[l].inc, cy, sy);
      }
    }
    s += haze_ambient * vec3(0.50, 0.38, 0.90);          // the mist itself catches stray light
    acc   += s * (dens * dt * trans);
    trans *= exp(-dens * dt * haze_extinction);
  }
  return acc;
}

// ---------------------------------------------------------------- shading
vec3 background(vec3 rd) {
  float k = rd.y * 0.5 + 0.5;
  return mix(vec3(0.010, 0.006, 0.020), vec3(0.030, 0.012, 0.050), k);
}

#ifndef PASS_VOLUME
// Generic lit surface: .obj geometry and (via shade_room) the procedural room.
// view = unit vector from the surface towards the viewer.
vec3 shade_surface(vec3 p, vec3 n, vec3 alb, float metal, float rough, vec3 emis,
                   vec3 view, bool beams) {
  vec3  diff_alb = alb * (1.0 - metal);
  vec3  spec_col = mix(vec3(0.04), alb, metal);
  float shin     = exp2(1.0 + 9.0 * (1.0 - clamp(rough, 0.0, 1.0)));

  vec3 col = diff_alb * vec3(0.10, 0.07, 0.16) + emis;     // ambient + emissive

  int  n_lights = min(num_lights, MAX_LIGHTS);
  vec3 lit_d = vec3(0.0);
  vec3 lit_s = vec3(0.0);
  for (int l = 0; l < n_lights; l++) {
    Light L = lights[l];
    vec3  v  = p - L.pos;
    float d2 = dot(v, v);
    vec3  ld = v * inversesqrt(max(d2, 1e-8));
    float cone = smoothstep(L.cos_outer, L.cos_inner, dot(ld, L.dir));
    if (cone <= 0.0) continue;
    float ndl = max(dot(n, -ld), 0.0);
    if (ndl <= 0.0) continue;
    vec3 li = L.color * (cone * L.intensity / (1.0 + L.falloff * d2) * ball_shadow(p, L.pos));
    lit_d += li * ndl;
    vec3 hv = normalize(-ld + view);
    lit_s += li * (pow(max(dot(n, hv), 0.0), shin) * (shin + 8.0) * 0.0397887 * ndl);
  }
  col += diff_alb * lit_d * 1.5 + spec_col * lit_s;

  if (beams && beam_gain > 0.0) {
    float cy = cos(ball_yaw), sy = sin(ball_yaw);
    vec3 spots = vec3(0.0);
    for (int l = 0; l < n_lights; l++) {
      if (lights[l].hits_ball != 0) {
        spots += ball_beam(lights[l], p, n, lights[l].inc, cy, sy);
      }
    }
    col += 0.8 * beam_gain * spots;
  }
  return col;
}

// Old hardcoded room, kept as a fallback / for tile reflections.
vec3 shade_room(vec3 p, vec3 n, vec3 view, bool beams) {
  vec3 alb;
  if (n.y > 0.5) {
    vec2  g  = floor(p.xz * 0.5);
    float ch = mod(g.x + g.y, 2.0);
    alb = mix(vec3(0.05, 0.045, 0.06), vec3(0.14, 0.12, 0.15), ch);
  } else if (n.y < -0.5) {
    alb = vec3(0.04, 0.035, 0.05);
  } else {
    vec2  uv   = abs(n.x) > 0.5 ? p.zy : p.xy;
    vec2  f    = abs(fract(uv * 0.5) - 0.5);
    float line = smoothstep(0.47, 0.5, max(f.x, f.y));
    alb = vec3(0.10, 0.07, 0.14) * (1.0 - 0.6 * line);
  }
  return shade_surface(p, n, alb, 0.0, 0.85, vec3(0.0), view, beams);
}

// What a mirror tile "sees" besides the haze: the lit room + soft coloured lamp lobes.
vec3 environment(vec3 h, vec3 r) {
  vec3 c;
  if (procedural_room != 0) {
    vec3  wn;
    float tw = room_exit(h, r, wn);
    c = shade_room(h + r * tw, wn, -r, false);
  } else {
    c = background(r);   // tiles can't see the meshes yet (see notes)
  }
  int n_lights = min(num_lights, MAX_LIGHTS);
  for (int l = 0; l < n_lights; l++) {
    Light L = lights[l];
    c += L.color * L.intensity * 0.012 * pow(max(dot(r, normalize(L.pos - h)), 0.0), 6.0);
  }
  return c;
}

vec3 shade_ball(vec3 h, vec3 rd, float pix_world, float jitter) {
  vec3 ng   = h / ball_radius;
  Tile tile = get_tile(ng);

  // Anti-aliased tile edge: signed distance (radians of arc) to the mirror border.
  float cosv   = max(dot(ng, -rd), 0.15);
  float foot   = pix_world / (ball_radius * cosv);
  float edge   = min(0.5 * tile.size.x - grout - abs(tile.arc.x),
                     0.5 * tile.size.y - grout - abs(tile.arc.y));
  float mirror = smoothstep(-0.75 * foot, 0.75 * foot, edge);

  int n_lights = min(num_lights, MAX_LIGHTS);

  // Direct light on the ball body (grout and a faint sheen on the tiles).
  vec3 lit = vec3(0.0);
  for (int l = 0; l < n_lights; l++) {
    Light L = lights[l];
    vec3  v  = h - L.pos;
    float d2 = dot(v, v);
    vec3  ld = v * inversesqrt(max(d2, 1e-8));
    float cone = smoothstep(L.cos_outer, L.cos_inner, dot(ld, L.dir));
    lit += L.color * (cone * L.intensity / (1.0 + L.falloff * d2) * max(dot(ng, -ld), 0.0));
  }
  vec3 body = vec3(0.015, 0.016, 0.022) + lit * 0.03;

  if (mirror <= 0.001) return body;

  vec3 r    = reflect(rd, tile.normal);
  vec3 refl = environment(h, r);

  // The tile reflects the hazy beams too (up to the wall the reflected ray hits).
  vec3  rwn;
  float rt1 = min(ray_sphere(h, r, volume_radius).y, room_exit(h, r, rwn));
  float tr;
  vec3 vol = march(h, r, 0.03, rt1, jitter, REFLECT_STEPS, false, tr);
  refl = refl * tr + vol;

  // Lamps glinting in the tiles.
  for (int l = 0; l < n_lights; l++) {
    Light L = lights[l];
    float c     = dot(r, normalize(L.pos - h));
    float glint = smoothstep(0.9982, 0.99995, c);
    float cone  = smoothstep(L.cos_outer, L.cos_inner, dot(normalize(h - L.pos), L.dir));
    refl += L.color * (glint * cone * L.intensity * 2.0);
  }

  vec3 mirror_col = refl * vec3(0.92, 0.95, 1.00) + lit * 0.04;
  return mix(body, mirror_col, mirror);
}

// Visible lamp lenses: hot disc + soft halo, sized in WORLD units so they
// shrink and grow with distance from the camera.
vec3 lamp_glare(vec3 ro, vec3 rd, float t_block, float pix) {
  vec3 g = vec3(0.0);
  int n_lights = min(num_lights, MAX_LIGHTS);
  for (int l = 0; l < n_lights; l++) {
    Light L = lights[l];
    vec3  tl = L.pos - ro;
    float t  = dot(tl, rd);
    if (t <= 0.0 || t > t_block) continue;

    // World-space distance from this camera ray to the lamp centre.
    float perp = length(tl - rd * t);

    float c_cam   = dot(L.dir, normalize(ro - L.pos));
    float in_cone = smoothstep(L.cos_outer, L.cos_inner, c_cam);
    float facing  = mix(0.03, 1.0, in_cone);
    float power   = L.intensity * 4;

    // Match the visible hot disc to this light's beam start radius.
    // Keep the soft halo proportionally larger than the disc.
    float lens_base_r = max(L.beam_start_radius, 0.0);
    float halo_base_r = lens_base_r * (0.12 / 0.07);

    // Keep far-away lamps at least ~1.5 px wide so they don't alias or vanish,
    // and dim them by the area ratio so they don't get brighter than they should.
    float min_r = 1.5 * pix * t;
    float lens_r = max(lens_base_r, min_r);
    float area_k = (lens_base_r * lens_base_r) / (lens_r * lens_r);

    float lens = 1.0 - smoothstep(0.5 * lens_r, lens_r, perp);
    float halo_r = max(halo_base_r, min_r);
    float halo = (halo_r * halo_r) / (perp * perp + halo_r * halo_r);
    float halo_k = (halo_base_r * halo_base_r) / (halo_r * halo_r);

    g += L.color * power * facing * (lens * 6.0 * area_k + halo * 0.4 * halo_k);
  }
  return g;
}
#endif

// ---------------------------------------------------------------- main
void main() {
#ifdef PASS_VOLUME
  vec2 frag = gl_FragCoord.xy * (resolution / target_size);
  float jit = ign(gl_FragCoord.xy);
#else
  vec2 frag = gl_FragCoord.xy;
  float jit = ign(frag);
#endif

  float pix;
  vec3  ro = cam_pos;
  vec3  rd = camera_dir(frag, pix);

  vec3  wn;
  float tw  = room_exit(ro, rd, wn);
  vec2  vb  = ray_sphere(ro, rd, volume_radius);
  float vt0 = max(vb.x, 0.0);

#ifdef PASS_VOLUME
  // Nearest of the four full-res texels under this low-res texel (keeps haze off object edges).
  vec2  uv = gl_FragCoord.xy / target_size;
  vec2  o  = 0.25 / target_size;
  float d  = min(min(textureLod(g_depth, uv + vec2( o.x,  o.y), 0.0).r,
                     textureLod(g_depth, uv + vec2(-o.x,  o.y), 0.0).r),
                 min(textureLod(g_depth, uv + vec2( o.x, -o.y), 0.0).r,
                     textureLod(g_depth, uv + vec2(-o.x, -o.y), 0.0).r));
#else
  float d = texelFetch(g_depth, ivec2(gl_FragCoord.xy), 0).r;
#endif
  float tg     = geometry_t(d, rd);
  bool  has_geo = tg < tw + 0.02;             // geometry inside the room bounds wins
  float t_surf = has_geo ? tg : tw;           // what this ray ends on
  float vt1    = min(vb.y, t_surf);           // haze stops there

#ifdef PASS_VOLUME
  float trans;
  vec3 vol = march(ro, rd, vt0, vt1, jit, STEPS, true, trans);
  FragColor = vec4(vol, trans);
#else
  vec2 bh  = ray_sphere(ro, rd, ball_radius);
  bool hit = bh.y > 0.0 && bh.x > 0.0 && bh.x < t_surf;   // geometry can hide the ball

  float trans;
  vec3  vol;
  vec3  base;
  if (hit) {
    vol  = march(ro, rd, vt0, min(vt1, bh.x), jit, STEPS, true, trans);
    base = shade_ball(ro + rd * bh.x, rd, pix * bh.x, jit);
  } else {
    vec4 v = textureLod(vol_tex, frag / resolution, 0.0);
    vol    = v.rgb;
    trans  = v.a;
    vec3 p = ro + rd * t_surf;
    if (has_geo) {
      ivec2 px = ivec2(gl_FragCoord.xy);
      vec4 a   = texelFetch(g_albedo, px, 0);
      vec4 nr  = texelFetch(g_normal, px, 0);
      vec3 em  = texelFetch(g_emissive, px, 0).rgb;
      base = shade_surface(p, normalize(nr.xyz), a.rgb, a.a, nr.a, em, -rd, true);
    } else if (procedural_room != 0) {
      base = shade_room(p, wn, -rd, true);
    } else {
      base = background(rd);
    }
  }

  vec3 col = base * trans + vol;
  col += lamp_glare(ro, rd, hit ? bh.x : t_surf, pix) * trans;
  col = aces(col * exposure);
  col = pow(col, vec3(1.0 / 2.2));
  col += (hash13(vec3(frag, 1.0)) - 0.5) / 255.0;

  FragColor = vec4(col, 1.0);
#endif
}