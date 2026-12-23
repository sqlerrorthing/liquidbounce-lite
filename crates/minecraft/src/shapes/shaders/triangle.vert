#include "instance.glsl"

layout(location = 0) out vec4 color;

void main() {
    vec3 position = gl_VertexIndex == 0 ? Origin.xyz : gl_VertexIndex == 1 ? Right.xyz : Up.xyz;
    gl_Position = Projection * View * vec4(position, 1.0);
    color = Color;
}
