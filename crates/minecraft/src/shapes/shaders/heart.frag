#version 330
#extension GL_ARB_separate_shader_objects : require

layout(location = 0) in vec4 color;
layout(location = 2) in vec2 point;

layout(location = 0) out vec4 fragColor;

// How far p is from a heart with its tip at 0, below 0 inside of it
float sdHeart(vec2 p) {
    p.x = abs(p.x);
    if (p.y + p.x > 1.0) {
        return length(p - vec2(0.25, 0.75)) - sqrt(2.0) / 4.0;
    }

    vec2 toTop = p - vec2(0.0, 1.0);
    vec2 toSide = p - 0.5 * max(p.x + p.y, 0.0);
    return sqrt(min(dot(toTop, toTop), dot(toSide, toSide))) * sign(p.x - p.y);
}

void main() {
    const vec2 HALF_SIZE = vec2(0.6035534, 0.5517767);
    // With some room for the smooth edge
    vec2 p = point * HALF_SIZE * 1.02 + vec2(0.0, HALF_SIZE.y);
    float distance = sdHeart(p);
    float pixel = max(fwidth(distance), 1e-4) * 1.5;

    fragColor = color;
    fragColor.a *= 1.0 - smoothstep(-pixel, 0.0, distance);
    if (fragColor.a < 0.001) {
        discard;
    }
}
