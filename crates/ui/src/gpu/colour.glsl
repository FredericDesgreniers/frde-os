// Colours one in. What each number means is in `kind` of `gpu.frde`, and `simulated_pixel` in `quad.frde` does the same sums. A colour's
// parts go up to 255 and what it's mixed with to 256. What is in capitals comes from `quad.frde` too.
flat in ivec4 shape, look, more;
uniform sampler2D other, kept, once;
out vec4 result;

ivec3 parts(int c) { return ivec3(c >> 16, c >> 8, c) & 255; }
ivec3 blend(ivec3 under, ivec3 over, int a) { return (under * (256 - a) + over * a) >> 8; }
ivec4 dot_at(ivec2 at) { return ivec4(texelFetch(other, at, 0) * 255.0 + 0.5); }

int corner(int radius, ivec2 at) {
  vec2 d = vec2(2 * (radius - at) - 1);
  return clamp(radius * 256 + 128 - int(128.0 * sqrt(dot(d, d))), 0, 256);
}
/** How far a place is from the nearest sides. */
ivec2 inward(ivec2 p) { return min(p - shape.xy, shape.xy + shape.zw - 1 - p); }
int covered(int radius, ivec2 p) {
  ivec2 d = inward(p);
  return max(d.x, d.y) >= radius || min(d.x, d.y) >= radius ? 256 : corner(radius, d);
}
int soft(int x, int of, int strength) {
  int left = clamp(of - x, 0, of) * 256 / max(of, 1);
  return ((left * left >> 8) * strength) >> 8;
}

ivec3 limited(ivec3 p) {
  int grey = (p.r * 3 + p.g * 6 + p.b) / 10;
  p = blend(clamp(grey + (p - grey) * 3 / 2, 0, 255), parts(look.y), look.z);
  bool light = more.w > 255;
  int limit = more.w & 255;
  if (light) p = 255 - p;
  int most = max(p.r, max(p.g, p.b));
  if (most > limit) p = p * (limit * 256 / most) >> 8;
  return light ? 255 - p : p;
}
/** The blurred picture, smooth between its pixels. */
ivec3 blurred(ivec2 p, bool glass) {
  int cell = more.z;
  ivec2 last = textureSize(other, 0) - 1;
  int v = clamp((2 * (p.y - more.y) + 1) * 128 / cell - 128, 0, last.y * 256);
  int x = p.x - more.x - cell / 2;
  int from = x < 0 ? -((cell - 1 - x) / cell) : x / cell;
  int across = (2 * (x - from * cell) + 1) * 128 / cell;
  ivec2 a = ivec2(clamp(from, 0, last.x), v >> 8), b = ivec2(clamp(from + 1, 0, last.x), min(a.y + 1, last.y));
  ivec3 c[4] = ivec3[4](dot_at(a).rgb, dot_at(ivec2(a.x, b.y)).rgb, dot_at(ivec2(b.x, a.y)).rgb, dot_at(b).rgb);
  if (glass) for (int i = 0; i < 4; i++) c[i] = limited(c[i]);
  return blend(blend(c[0], c[1], v & 255), blend(c[2], c[3], v & 255), across);
}

int wave(int angle) {
  int half_way = angle & 0x7fff, v = half_way * (0x8000 - half_way) >> 20;
  return (angle & 0x8000) == 0 ? v : -v;
}
vec3 between(vec3 a, vec3 b, float part) { return a + (b - a) * clamp(part, 0.0, 1.0); }
/** Hills under a sky, with the light of the sun about to come up: wallpaper in glass.frde. */
ivec3 wall(ivec2 p) {
  int w = shape.z, h = shape.w;
  vec3 dawn = vec3(parts(shape.y));
  float part = float(p.y), middle = float(h * HORIZON / 32), reach = float(h * SUN.z / 32);
  vec3 c = part < middle ? between(vec3(parts(look.y)), vec3(parts(look.z)), part / middle) : between(vec3(parts(look.z)), vec3(parts(look.w)), (part - middle) / middle);
  vec2 sun = vec2(p - ivec2(w / 2 - h * SUN.x / 32, h * SUN.y / 32)) / vec2(reach, reach * 0.625);
  float lit = max(1.0 - dot(sun, sun), 0.0);
  lit = lit * lit * float(shape.x) / 256.0;
  c = between(c, dawn, lit);
  for (int i = 0; i < 5; i++) {
    ivec4 hill = HILLS[i];
    int along = (p.x - w / 2) * hill.z / h, faster = (p.x - w / 2) * (hill.z * 5 / 2) / h;
    int inside = p.y * 256 + 128 - h * hill.x - hill.y * h / 256 * (wave(along + hill.w) + wave(faster + hill.w) / 3);
    if (inside <= 0) continue;
    float from = float(i) / 4.0, down = float(inside >> 8) / float(max(h / 6, 1));
    vec3 shade = between(between(vec3(parts(more.x)), vec3(parts(more.z)), from), between(vec3(parts(more.y)), vec3(parts(more.w)), from), down);
    if (i < HILLS_IN_THE_SUN) shade = between(shade, dawn, lit / float(2 << i));
    c = between(c, shade, float(inside) / float(max(256 * h / 800 * max(5 - 2 * i, 1), 256)));
  }
  // The steps between colours would show without this.
  int grain = ((p.x * GRAIN.x + p.y * GRAIN.y) & 0xffff) * GRAIN.z >> 8 & 255;
  return min(ivec3(c * 256.0) + grain >> 8, 255);
}

void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  ivec3 colour = parts(look.y);
  int a = look.z;
  switch (look.x) {
    case ROUNDED: {
      int part = (p.y - shape.y) * 256 / max(shape.w, 1);
      colour = blend(colour, parts(more.x), part);
      a = (a * (256 - part) + more.y * part) >> 8;
      a = covered(look.w, p) * a >> 8;
      break;
    }
    case LINED: {
      int radius = look.w, thick = more.x;
      ivec2 d = inward(p);
      int on;
      if (d.y >= radius || d.x >= radius) on = min(d.x, d.y) < thick ? 256 : 0;
      else {
        int inner = min(d.x, d.y) >= thick ? corner(radius - thick, d - thick) : 0;
        int outer = corner(radius, d);
        on = outer - min(inner, outer);
      }
      int lit = a * (256 - min((p.y - shape.y) / more.z, 16) * (256 - more.y) / 16) >> 8;
      a = on * lit >> 8;
      break;
    }
    case MASK: {
      ivec2 at = p - shape.xy + more.yz;
      int on = int((look.w == 0 ? texelFetch(kept, at, 0).r : texelFetch(once, at, 0).r) * 255.0 + 0.5);
      on += on >> 7;
      if (more.x == 1) on += on * (256 - on) >> 10;
      a = on * a >> 8;
      break;
    }
    case LINE: {
      ivec2 at = more.x == 1 ? p.yx : p;
      float middle = float(shape.y * 256 + 128) + trunc(float(shape.w - shape.y) * 256.0 * float(at.x - shape.x) / float(max(shape.z - shape.x, 1)));
      float side = float(look.w / 2), here = float(at.y * 256);
      a = int(clamp(min(middle + side, here + 256.0) - max(middle - side, here), 0.0, 256.0)) * a >> 8;
      break;
    }
    case HALO: {
      int radius = look.w, reach = more.x;
      ivec2 low = shape.xy + ivec2(radius, radius + more.y), high = low + shape.zw - 2 * radius;
      vec2 d = vec2(max(max(low - p, p - high + 1), 0));
      a = soft(max(int(sqrt(dot(d, d))) - radius, 0), reach, a);
      ivec2 inside = inward(p);
      if (min(inside.x, inside.y) >= 0) a = a * (256 - covered(radius, p)) >> 8;
      break;
    }
    case GLOW: {
      vec2 size = vec2(shape.zw), d = (vec2(p - shape.xy) * 2.0 + 1.0 - size) / size;
      a = soft(int(d.x * d.x * 1024.0) + int(d.y * d.y * 1024.0), 1024, a);
      break;
    }
    case COPY: {
      colour = dot_at(p - more.zw).rgb;
      if (look.w == DOWN) {
        int part = clamp((p.y - more.x) * 256 / (more.y - more.x), 0, 256);
        a = part * part * (768 - 2 * part) >> 16;
      } else if (look.w == ASIDE) a = clamp((p.x - more.x) * 256 / (more.y - more.x), 0, 256);
      else if (look.w == CORNERS) a = 256 - covered(more.x, p);
      break;
    }
    case PICTURE: {
      ivec4 c = dot_at((p - shape.xy) * textureSize(other, 0) / shape.zw);
      colour = c.rgb;
      a = covered(more.x, p) * (look.w == 1 ? 256 : (255 - c.a) * 256 / 255) >> 8;
      break;
    }
    case GROWN: {
      ivec2 from = ivec2(look.w, more.x), by = p - shape.xy;
      // In two parts, or it wouldn't fit in 32 bits.
      ivec2 at = (from >> 16) + by * (more.y >> 16) + ((from & 0xffff) + by * (more.y & 0xffff) >> 16);
      if (min(at.x, at.y) >= 0 && all(lessThan(at, textureSize(other, 0)))) colour = dot_at(at).rgb;
      break;
    }
    case GLASS: {
      int n = more.z / 4, above = p.y - shape.y, below = shape.y + shape.w - 1 - p.y;
      int up = max(LENS * n - above, 0), down = max(LENS * n - below, 0);
      colour = blurred(ivec2(p.x, p.y - up * up / (5 * n) + down * down / (5 * n)), true);
      colour = blend(colour, ivec3(255), soft(above, SHEEN.x * n, SHEEN.y) + soft(below, SHEEN.z * n, SHEEN.w));
      a = covered(look.w, p);
      break;
    }
    case FAR:
      colour = blend(blurred(p, false), colour, a);
      a = 256;
      break;
    case INK: {
      vec4 on = abs(texelFetch(other, p - shape.xy, 0));
      ivec4 strong = ivec4(look.y, look.z, look.w, more.x) >> 24 & 255, cover = ivec4(min(on, 1.0) * 256.0 + 0.5) * (strong + (strong >> 7)) + 128 >> 8;
      int inks[4] = int[4](look.y, look.z, look.w, more.x);
      // What is left of the colour below, and what comes over it.
      float left = 1.0;
      vec3 over = vec3(0);
      for (int i = 0; i < 4; i++) {
        float part = float(cover[i]) / 256.0;
        over = over * (1.0 - part) + vec3(parts(inks[i])) * part;
        left *= 1.0 - part;
      }
      if (left >= 1.0) discard;
      result = vec4(over / 255.0 / (1.0 - left), 1.0 - left);
      return;
    }
    case WALL:
      colour = wall(p);
      a = 256;
      break;
  }
  if (a <= 0) discard;
  result = vec4(vec3(colour) / 255.0, float(a) / 256.0);
}
