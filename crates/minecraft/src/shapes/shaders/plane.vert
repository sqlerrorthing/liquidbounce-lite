#include "instance.glsl"

layout(location = 0) out vec4 color;
layout(location = 1) flat out vec4 endColor;
// From -1 at the left and lower edges to 1 at the others
layout(location = 2) out vec2 point;
layout(location = 3) flat out float hole;

void main() {
    vec2 at = corner(gl_VertexIndex);
    // How much of it there is
    at.x *= Right.w;
    point = at * 2.0 - 1.0;

    vec3 position = Origin.xyz + point.x * Right.xyz + point.y * Up.xyz;
    gl_Position = Projection * View * vec4(position, 1.0);
    color = Color;
    endColor = EndColor;
    hole = Up.w;
}
