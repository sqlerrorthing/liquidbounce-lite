#version 330
#extension GL_ARB_separate_shader_objects : require

uniform sampler2D Picture;

layout(location = 0) in vec4 color;
layout(location = 2) in vec2 point;

layout(location = 0) out vec4 fragColor;

void main() {
    // The first row of the picture is its upper edge.
    fragColor = texture(Picture, vec2(point.x, -point.y) * 0.5 + 0.5) * color;
    if (fragColor.a == 0.0) {
        discard;
    }
}
