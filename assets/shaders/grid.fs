#version 330 core

uniform int width;
uniform int height;
uniform usampler2D grid;
uniform vec2 grid_size;
uniform vec2 offset;
uniform vec2 scaling;

in vec2 uv;
out vec4 FragColor;

void main() {
  vec2 gridSize = grid_size / scaling; 
  vec2 cell_size = vec2(gridSize.x / width, gridSize.y / height);
  vec2 pos = gl_FragCoord.xy;
  if(pos.x < 0 + offset.x|| pos.x > gridSize.x + offset.x||
    pos.y < 0 + offset.y|| pos.y > gridSize.y + offset.y) {
    FragColor = vec4(0.0, 0.0, 0.0, 1.0);
    return;
  }
    // FragColor = vec4(1.0, 1.0, 1.0, 1.0);

  // return;
  ivec2 cell = ivec2((pos - offset) / cell_size);
  cell = clamp(cell, ivec2(0), ivec2(width - 1, height - 1));
  cell.y = height - 1 - cell.y; 

  uint alive = texelFetch(grid, cell, 0).r; 
  if( alive == 0u) {
    FragColor = vec4(0.0, 0.0, 0.0, 1.0);
  }
  else if (alive == 255u){
    FragColor = vec4(1.0, 1.0, 1.0, 1.0);
  }
  else {
    FragColor = vec4(1.0, 0.0, 0.0, 1.0);
  }
}