#version 330
#extension GL_ARB_separate_shader_objects : require

layout(location = 0) in vec2 texCoord;
layout(location = 0) out vec4 fragColor;

uniform sampler2D entityColor;
uniform sampler2D entityDepth;
uniform sampler2D sceneDepth;

layout(std140) uniform Silhouette {
    vec4 silhouetteColor;
};

void main() {
    vec4 color = textureLod(entityColor, texCoord, 0.0);
    if (color.a == 0.0) {
        discard;
    }

    if (textureLod(entityDepth, texCoord, 0.0).r > textureLod(sceneDepth, texCoord, 0.0).r + 0.00001) {
        discard;
    }
    fragColor = vec4(silhouetteColor.rgb, silhouetteColor.a * color.a);
}
