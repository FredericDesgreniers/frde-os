// Makes part of a picture smaller, or averages each pixel with two on both sides.
uniform sampler2D other;
uniform ivec4 area;
uniform int cell;
uniform ivec2 way;
out vec4 result;
ivec3 dot_at(ivec2 at) { return ivec3(texelFetch(other, at, 0).rgb * 255.0 + 0.5); }
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  ivec3 sum = ivec3(0);
  if (cell > 0) {
    for (int y = 0; y < cell; y++) for (int x = 0; x < cell; x++) sum += dot_at(area.xy + min(p * cell + ivec2(x, y), area.zw - 1));
    sum /= cell * cell;
  } else {
    ivec2 last = textureSize(other, 0) - 1;
    for (int i = -2; i <= 2; i++) sum += dot_at(clamp(p + way * i, ivec2(0), last));
    sum /= 5;
  }
  result = vec4(vec3(sum) / 255.0, 1);
}
