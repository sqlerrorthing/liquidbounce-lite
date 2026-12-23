#include "instance.glsl"

layout(location = 0) out vec4 color;

const int SEGMENTS = 40;

void main() {
    vec2 at = corner(gl_VertexIndex % 6);
    float angle = (float(gl_VertexIndex / 6) + at.x) / float(SEGMENTS) * TAU;
    vec3 position = vec3(cos(angle) * Right.w, at.y * Up.w, sin(angle) * Right.w);

    gl_Position = Projection * View * vec4(Origin.xyz + position, 1.0);
    color = mix(Color, EndColor, at.y);
}
