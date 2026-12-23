#version 330
#extension GL_ARB_separate_shader_objects : require

// One instance for each thing to draw, see `Instance`.
layout(location = 0) in vec4 Area;
layout(location = 1) in vec4 Shape;
layout(location = 2) in vec4 Radii;
layout(location = 3) in vec4 Color;
layout(location = 4) in vec4 EndColor;
layout(location = 5) in vec4 BorderColor;
layout(location = 6) in vec4 Sides;
layout(location = 7) in vec4 Extra;
layout(location = 8) in vec4 Kind;

layout(location = 0) out vec2 point;
layout(location = 1) flat out vec4 shape;
layout(location = 2) flat out vec4 radii;
layout(location = 3) flat out vec4 color;
layout(location = 4) flat out vec4 endColor;
layout(location = 5) flat out vec4 borderColor;
layout(location = 6) flat out vec4 sides;
layout(location = 7) flat out vec4 extra;
layout(location = 8) flat out float kind;

void main() {
    // Two triangles: 0 1 2, 2 1 3.
    int corner = gl_VertexIndex < 3 ? gl_VertexIndex : gl_VertexIndex == 3 ? 2 : gl_VertexIndex == 4 ? 1 : 3;
    point = vec2((corner & 1) == 0 ? Area.x : Area.z, corner < 2 ? Area.y : Area.w);
    // The first row of the picture is the first of the texture, as in one that is uploaded.
    gl_Position = vec4(point / Kind.yz * 2.0 - 1.0, 0.0, 1.0);

    shape = Shape;
    radii = Radii;
    color = Color;
    endColor = EndColor;
    borderColor = BorderColor;
    sides = Sides;
    extra = Extra;
    kind = Kind.x;
}
