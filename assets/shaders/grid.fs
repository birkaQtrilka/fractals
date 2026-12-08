#version 330 core

uniform int width;
uniform int height;
uniform usampler2D grid;
uniform vec2 grid_size;
uniform vec2 offset;
uniform vec2 scaling;

in vec2 uv;
out vec4 FragColor;

uint fetch_cell(ivec2 c) {
  c = clamp(c, ivec2(0), ivec2(width - 1, height - 1));
  return texelFetch(grid, c, 0).r;
}

void main() {
  vec2 gridSize = grid_size / scaling;
  vec2 cell_size = vec2(gridSize.x / float(width), gridSize.y / float(height));
  vec2 pos = gl_FragCoord.xy;

  if (pos.x < offset.x || pos.x > gridSize.x + offset.x ||
      pos.y < offset.y || pos.y > gridSize.y + offset.y) {
    FragColor = vec4(0.07, 0.09, 0.13, 1.0); // empty (dark slate)
    return;
  }

  ivec2 cell = ivec2((pos - offset) / cell_size);
  cell = clamp(cell, ivec2(0), ivec2(width - 1, height - 1));
  cell.y = height - 1 - cell.y;

  uint alive = texelFetch(grid, cell, 0).r;

  if (alive == 0u || alive == 255u) {
    FragColor = vec4(0.07, 0.09, 0.13, 1.0); // empty (dark slate)
  } else {
    float radius = min(float(width), float(height)) / 2.0;
    vec2 mid = vec2(float(width / 2), float(height / 2));
    float d = distance(vec2(cell), mid);

    // Past this radius, make any active cell pure gold
    if (d >= radius * 0.79) {
      FragColor = vec4(1.0, 0.729, 0.349, 1.0);
      return;
    }

    int neighbors = 0;
    for (int dy = -2; dy <= 2; dy++) {
      for (int dx = -2; dx <= 2; dx++) {
        if (dx == 0 && dy == 0) continue;
        uint n = fetch_cell(cell + ivec2(dx, dy));
        if (n != 0u && n != 255u) {
          neighbors++;
        }
      }
    }

    float t = float(neighbors) / 24.0;
    t = t * t;
    vec3 start = vec3(0.8, 0.28, 0.18);
    vec3 end   = vec3(1.00, 0.85, 0.35);

    if (t < 0.2) {
      FragColor = vec4(0.06, 0.06, 0.06, 1.0);
    } else {
      FragColor = vec4(mix(start, end, t), 1.0);
    }
  }
}