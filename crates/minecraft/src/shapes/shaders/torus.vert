#include "instance.glsl"

layout(location = 0) out vec4 color;
layout(location = 1) out vec3 viewPosition;
layout(location = 2) out vec3 viewNormal;
layout(location = 3) flat out float reflectivity;

const int SEGMENTS = 40;

void main() {
    int cell = gl_VertexIndex / 6;
    vec2 at = vec2(cell / SEGMENTS, cell % SEGMENTS) + corner(gl_VertexIndex % 6);
    // Around the middle, and then around the ring
    vec2 angle = at / float(SEGMENTS) * TAU;
    vec3 outwards = vec3(cos(angle.x), 0.0, sin(angle.x));
    vec3 normal = outwards * cos(angle.y) + vec3(0.0, sin(angle.y), 0.0);
    vec3 position = Origin.xyz + outwards * Right.w + normal * Up.w;

    viewPosition = (View * vec4(position, 1.0)).xyz;
    gl_Position = Projection * vec4(viewPosition, 1.0);
    viewNormal = mat3(View) * normal;
    color = Color;
    reflectivity = Origin.w;
}
