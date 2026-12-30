flat in ivec4 shape, look, more;
out vec4 result;

float covered_to_the_right_of(float u) { return u <= 0.0 ? 0.0 : u < 1.0 ? u * u * 0.5 : u - 0.5; }
float part_to_the_right_of_an_edge(ivec2 a, ivec2 b) {
  float top = float(clamp(a.y, 0, 256)), foot = float(clamp(b.y, 0, 256));
  if (top == foot) return 0.0;
  float slope = float(b.x - a.x) / float(b.y - a.y);
  float u = 1.0 - (float(a.x) + (top - float(a.y)) * slope) / 256.0, v = 1.0 - (float(a.x) + (foot - float(a.y)) * slope) / 256.0;
  float part = min(u, v) >= 1.0 ? 1.0 : max(u, v) <= 0.0 ? 0.0 : abs(u - v) < 0.02 ? clamp((u + v) * 0.5, 0.0, 1.0) : (covered_to_the_right_of(v) - covered_to_the_right_of(u)) / (v - u);
  // WHY: whole 256ths, because sums of those are exact.
  return floor(part * (foot - top) + 0.5) / 256.0;
}
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy) * 256;
  int layer = more.x;
  float on = part_to_the_right_of_an_edge(shape.xy - p, shape.zw - p) + part_to_the_right_of_an_edge(shape.zw - p, look.xy - p) + part_to_the_right_of_an_edge(look.xy - p, look.zw - p) + part_to_the_right_of_an_edge(look.zw - p, shape.xy - p);
  result = vec4(equal(ivec4(0, 1, 2, 3), ivec4(layer))) * on;
}
