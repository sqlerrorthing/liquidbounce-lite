#version 330
#extension GL_ARB_separate_shader_objects : require

layout(location = 0) in vec4 color;
layout(location = 2) in vec2 point;

layout(location = 0) out vec4 fragColor;

// In pixels
const float WIDTH = 2.0;

void main() {
    // Below 0 inside of the circle
    float distance = length(point) - 1.0;
    float pixel = fwidth(distance);
    float outside = smoothstep(-pixel, 0.0, distance);
    float inside = 1.0 - smoothstep(-(WIDTH + 1.0) * pixel, -(WIDTH - 1.0) * pixel, distance);

    fragColor = color;
    fragColor.a *= (1.0 - outside) * (1.0 - inside);
    if (fragColor.a < 0.001) {
        discard;
    }
}
