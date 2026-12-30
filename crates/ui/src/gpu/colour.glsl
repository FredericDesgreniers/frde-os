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
ivec2 from_nearest_sides(ivec2 p) { return min(p - shape.xy, shape.xy + shape.zw - 1 - p); }
int covered(int radius, ivec2 p) {
  ivec2 d = from_nearest_sides(p);
  return max(d.x, d.y) >= radius || min(d.x, d.y) >= radius ? 256 : corner(radius, d);
}
int fades_softly(int x, int of, int strength) {
  int left = clamp(of - x, 0, of) * 256 / max(of, 1);
  return ((left * left >> 8) * strength) >> 8;
}

ivec3 behind_glass(ivec3 p) {
  int grey = (p.r * 3 + p.g * 6 + p.b) / 10;
  p = blend(clamp(grey + (p - grey) * 3 / 2, 0, 255), parts(look.y), look.z);
  int limit_and_256_if_light = more.w, limit = limit_and_256_if_light & 255;
  bool light = limit_and_256_if_light > 255;
  if (light) p = 255 - p;
  int most = max(p.r, max(p.g, p.b));
  if (most > limit) p = p * (limit * 256 / most) >> 8;
  return light ? 255 - p : p;
}
ivec3 blurred(ivec2 p, bool glass) {
  ivec2 blur_begins_at = more.xy;
  int cell = more.z;
  ivec2 last = textureSize(other, 0) - 1;
  int v = clamp((2 * (p.y - blur_begins_at.y) + 1) * 128 / cell - 128, 0, last.y * 256);
  int x = p.x - blur_begins_at.x - cell / 2;
  int from = x < 0 ? -((cell - 1 - x) / cell) : x / cell;
  int across = (2 * (x - from * cell) + 1) * 128 / cell;
  ivec2 a = ivec2(clamp(from, 0, last.x), v >> 8), b = ivec2(clamp(from + 1, 0, last.x), min(a.y + 1, last.y));
  ivec3 c[4] = ivec3[4](dot_at(a).rgb, dot_at(ivec2(a.x, b.y)).rgb, dot_at(ivec2(b.x, a.y)).rgb, dot_at(b).rgb);
  if (glass) for (int i = 0; i < 4; i++) c[i] = behind_glass(c[i]);
  return blend(blend(c[0], c[1], v & 255), blend(c[2], c[3], v & 255), across);
}

int wave(int angle) {
  int half_way = angle & 0x7fff, v = half_way * (0x8000 - half_way) >> 20;
  return (angle & 0x8000) == 0 ? v : -v;
}
vec3 between(vec3 a, vec3 b, float part) { return a + (b - a) * clamp(part, 0.0, 1.0); }
ivec3 wallpaper(ivec2 p) {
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
  int grain_that_hides_the_steps = ((p.x * GRAIN.x + p.y * GRAIN.y) & 0xffff) * GRAIN.z >> 8 & 255;
  return min(ivec3(c * 256.0) + grain_that_hides_the_steps >> 8, 255);
}

void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  ivec3 colour = parts(look.y);
  int a = look.z;
  switch (look.x) {
    case ROUNDED: {
      int radius = look.w, colour_at_the_foot = more.x, a_at_the_foot = more.y;
      int part = (p.y - shape.y) * 256 / max(shape.w, 1);
      colour = blend(colour, parts(colour_at_the_foot), part);
      a = (a * (256 - part) + a_at_the_foot * part) >> 8;
      a = covered(radius, p) * a >> 8;
      break;
    }
    case LINED: {
      int radius = look.w, thick = more.x, further_down_of_256 = more.y, scale = more.z;
      ivec2 d = from_nearest_sides(p);
      int on;
      if (d.y >= radius || d.x >= radius) on = min(d.x, d.y) < thick ? 256 : 0;
      else {
        int inner = min(d.x, d.y) >= thick ? corner(radius - thick, d - thick) : 0;
        int outer = corner(radius, d);
        on = outer - min(inner, outer);
      }
      int lit = a * (256 - min((p.y - shape.y) / scale, 16) * (256 - further_down_of_256) / 16) >> 8;
      a = on * lit >> 8;
      break;
    }
    case MASK: {
      bool kept_sheet = look.w == 0, a_little_stronger = more.x == 1;
      ivec2 corner_in_the_sheet = more.yz, at = p - shape.xy + corner_in_the_sheet;
      int on = int((kept_sheet ? texelFetch(kept, at, 0).r : texelFetch(once, at, 0).r) * 255.0 + 0.5);
      on += on >> 7;
      if (a_little_stronger) on += on * (256 - on) >> 10;
      a = on * a >> 8;
      break;
    }
    case LINE: {
      int thick_across_in_256ths = look.w;
      bool steep = more.x == 1;
      ivec2 at = steep ? p.yx : p;
      float middle = float(shape.y * 256 + 128) + trunc(float(shape.w - shape.y) * 256.0 * float(at.x - shape.x) / float(max(shape.z - shape.x, 1)));
      float side = float(thick_across_in_256ths / 2), here = float(at.y * 256);
      a = int(clamp(min(middle + side, here + 256.0) - max(middle - side, here), 0.0, 256.0)) * a >> 8;
      break;
    }
    case HALO: {
      int radius = look.w, reach = more.x, down = more.y;
      ivec2 low = shape.xy + ivec2(radius, radius + down), high = low + shape.zw - 2 * radius;
      vec2 d = vec2(max(max(low - p, p - high + 1), 0));
      a = fades_softly(max(int(sqrt(dot(d, d))) - radius, 0), reach, a);
      ivec2 inside = from_nearest_sides(p);
      if (min(inside.x, inside.y) >= 0) a = a * (256 - covered(radius, p)) >> 8;
      break;
    }
    case GLOW: {
      vec2 size = vec2(shape.zw), d = (vec2(p - shape.xy) * 2.0 + 1.0 - size) / size;
      a = fades_softly(int(d.x * d.x * 1024.0) + int(d.y * d.y * 1024.0), 1024, a);
      break;
    }
    case COPY: {
      int how_strong = look.w, start_or_radius = more.x, end = more.y;
      ivec2 its_corner = more.zw;
      colour = dot_at(p - its_corner).rgb;
      if (how_strong == DOWN) {
        int part = clamp((p.y - start_or_radius) * 256 / (end - start_or_radius), 0, 256);
        a = part * part * (768 - 2 * part) >> 16;
      } else if (how_strong == ASIDE) a = clamp((p.x - start_or_radius) * 256 / (end - start_or_radius), 0, 256);
      else if (how_strong == CORNERS) a = 256 - covered(start_or_radius, p);
      break;
    }
    case PICTURE: {
      bool nothing_shows_through = look.w == 1;
      int radius = more.x;
      ivec4 c = dot_at((p - shape.xy) * textureSize(other, 0) / shape.zw);
      colour = c.rgb;
      a = covered(radius, p) * (nothing_shows_through ? 256 : (255 - c.a) * 256 / 255) >> 8;
      break;
    }
    case GROWN: {
      ivec2 from_of_65536 = ivec2(look.w, more.x), by = p - shape.xy;
      int step_of_65536 = more.y;
      // WHY: in two parts, or it wouldn't fit in 32 bits.
      ivec2 at = (from_of_65536 >> 16) + by * (step_of_65536 >> 16) + ((from_of_65536 & 0xffff) + by * (step_of_65536 & 0xffff) >> 16);
      if (min(at.x, at.y) >= 0 && all(lessThan(at, textureSize(other, 0)))) colour = dot_at(at).rgb;
      break;
    }
    case GLASS: {
      int radius = look.w, cell = more.z, n = cell / 4, above = p.y - shape.y, below = shape.y + shape.w - 1 - p.y;
      int up = max(LENS * n - above, 0), down = max(LENS * n - below, 0);
      colour = blurred(ivec2(p.x, p.y - up * up / (5 * n) + down * down / (5 * n)), true);
      colour = blend(colour, ivec3(255), fades_softly(above, SHEEN.x * n, SHEEN.y) + fades_softly(below, SHEEN.z * n, SHEEN.w));
      a = covered(radius, p);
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
      float left_of_the_colour_below = 1.0;
      vec3 over = vec3(0);
      for (int i = 0; i < 4; i++) {
        float part = float(cover[i]) / 256.0;
        over = over * (1.0 - part) + vec3(parts(inks[i])) * part;
        left_of_the_colour_below *= 1.0 - part;
      }
      if (left_of_the_colour_below >= 1.0) discard;
      result = vec4(over / 255.0 / (1.0 - left_of_the_colour_below), 1.0 - left_of_the_colour_below);
      return;
    }
    case WALL:
      colour = wallpaper(p);
      a = 256;
      break;
  }
  if (a <= 0) discard;
  result = vec4(vec3(colour) / 255.0, float(a) / 256.0);
}
