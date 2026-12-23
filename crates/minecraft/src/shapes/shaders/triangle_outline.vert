#include "instance.glsl"

layout(location = 0) out vec4 color;

void main() {
    // 0 1, 1 2, 2 0
    int index = (gl_VertexIndex + 1) / 2 % 3;
    vec3 position = index == 0 ? Origin.xyz : index == 1 ? Right.xyz : Up.xyz;
    gl_Position = Projection * View * vec4(position, 1.0);
    color = Color;
}
