#include "camera.glsl"

// One instance for each shape, see `Instance`. Its positions are relative to the camera.
layout(location = 0) in vec4 Origin;
layout(location = 1) in vec4 Right;
layout(location = 2) in vec4 Up;
layout(location = 3) in vec4 Color;
layout(location = 4) in vec4 EndColor;

const float TAU = 6.28318530718;

// The corners of two triangles, which make a square from 0 to 1.
vec2 corner(int index) {
    return vec2(index > 1 && index < 5, index > 0 && index < 4);
}
