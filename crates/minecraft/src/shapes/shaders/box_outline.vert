#include "instance.glsl"

layout(location = 0) out vec4 color;

void main() {
    // Four edges go along each axis.
    int axis = gl_VertexIndex / 8;
    vec3 position;
    position[axis] = float(gl_VertexIndex % 2);
    position[(axis + 1) % 3] = float(gl_VertexIndex / 2 % 2);
    position[(axis + 2) % 3] = float(gl_VertexIndex / 4 % 2);

    gl_Position = Projection * View * vec4(Origin.xyz + position * Right.xyz, 1.0);
    color = Color;
}
