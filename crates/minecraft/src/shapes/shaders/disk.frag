#version 330
#extension GL_ARB_separate_shader_objects : require

// At the edge
layout(location = 0) in vec4 color;
// At the hole, or in the middle
layout(location = 1) flat in vec4 endColor;
layout(location = 2) in vec2 point;
layout(location = 3) flat in float hole;

layout(location = 0) out vec4 fragColor;

void main() {
    float distance = length(point);
    float pixel = max(fwidth(distance), 1e-4);
    float coverage = 1.0 - smoothstep(-pixel, 0.0, distance - 1.0);
    if (hole > 0.0) {
        coverage *= 1.0 - smoothstep(-pixel, 0.0, hole - distance);
    }

    float t = clamp((distance - hole) / max(1.0 - hole, 1e-4), 0.0, 1.0);
    fragColor = mix(endColor, color, t);
    fragColor.a *= coverage;
    if (fragColor.a <= 0.001) {
        discard;
    }
}
