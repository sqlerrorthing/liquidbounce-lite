#version 330
#extension GL_ARB_separate_shader_objects : require

layout(std140) uniform Camera {
    mat4 View;
    mat4 Projection;
};
