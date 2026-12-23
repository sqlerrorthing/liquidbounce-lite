#include "instance.glsl"

layout(location = 0) out vec4 color;

void main() {
    // Each axis has two faces.
    int axis = gl_VertexIndex / 12;
    vec2 at = corner(gl_VertexIndex % 6);
    vec3 position;
    position[axis] = float(gl_VertexIndex / 6 % 2);
    position[(axis + 1) % 3] = at.x;
    position[(axis + 2) % 3] = at.y;

    gl_Position = Projection * View * vec4(Origin.xyz + position * Right.xyz, 1.0);
    color = Color;
}
