// Puts each quad of the list in its place. The first row of a picture is the one at the top.
layout(location=0) in ivec4 seen;
layout(location=1) in ivec4 its_shape;
layout(location=2) in ivec4 its_look;
layout(location=3) in ivec4 its_more;
uniform vec2 size;
flat out ivec4 shape, look, more;
void main() {
  vec2 at = vec2(seen.xy + ivec2(gl_VertexID & 1, gl_VertexID >> 1) * seen.zw);
  gl_Position = vec4(at / size * 2.0 - 1.0, 0, 1);
  shape = its_shape; look = its_look; more = its_more;
}
