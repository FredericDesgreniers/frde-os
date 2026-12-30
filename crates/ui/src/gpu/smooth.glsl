// Makes part of a picture smaller, or averages each pixel with two on every side, twice in one go: to draw on another picture
// takes a phone far longer than to look at more pixels.
uniform sampler2D other;
uniform ivec4 area;
uniform int cell;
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
    // How often each pixel is in the average of averages, across and down. At an edge, those there count for the ones that are missing.
    ivec2 often[9];
    for (int i = 0; i < 9; i++) often[i] = ivec2(0);
    for (int i = -2; i <= 2; i++) for (int k = -2; k <= 2; k++) {
      ivec2 at = clamp(clamp(p + i, ivec2(0), last) + k, ivec2(0), last) - p + 4;
      often[at.x].x++;
      often[at.y].y++;
    }
    for (int y = 0; y < 9; y++) for (int x = 0; x < 9; x++) {
      int n = often[x].x * often[y].y;
      if (n > 0) sum += n * dot_at(p + ivec2(x, y) - 4);
    }
    sum = (sum + 312) / 625;
  }
  result = vec4(vec3(sum) / 255.0, 1);
}
