// Adds how much of each pixel a shape with four corners covers to one of four layers. A shape that turns the other way
// takes that away again, so a hole is one, and shapes next to each other leave no gap. `simulated_cover` in `quad.frde` does the same sums.
flat in ivec4 shape, look, more;
out vec4 result;

/** How much is covered to the right of a line that begins at `u`, all of it between 0 and 1. */
float so_far(float u) { return u <= 0.0 ? 0.0 : u < 1.0 ? u * u * 0.5 : u - 0.5; }
/** The part of this pixel that is to the right of an edge, whose ends are in 1/256 of it from its corner. */
float side(ivec2 a, ivec2 b) {
  float top = float(clamp(a.y, 0, 256)), foot = float(clamp(b.y, 0, 256));
  if (top == foot) return 0.0;
  float slope = float(b.x - a.x) / float(b.y - a.y);
  float u = 1.0 - (float(a.x) + (top - float(a.y)) * slope) / 256.0, v = 1.0 - (float(a.x) + (foot - float(a.y)) * slope) / 256.0;
  float part = min(u, v) >= 1.0 ? 1.0 : max(u, v) <= 0.0 ? 0.0 : abs(u - v) < 0.02 ? clamp((u + v) * 0.5, 0.0, 1.0) : (so_far(v) - so_far(u)) / (v - u);
  // In whole parts, which these sums keep exactly.
  return floor(part * (foot - top) + 0.5) / 256.0;
}
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy) * 256;
  float on = side(shape.xy - p, shape.zw - p) + side(shape.zw - p, look.xy - p) + side(look.xy - p, look.zw - p) + side(look.zw - p, shape.xy - p);
  result = vec4(equal(ivec4(0, 1, 2, 3), more.xxxx)) * on;
}
