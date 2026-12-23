#version 330
#extension GL_ARB_separate_shader_objects : require

uniform sampler2D Sprites;
uniform samplerBuffer Curves;

// The names follow `Instance`, and the numbers `Kind`.
layout(location = 0) in vec2 point;
layout(location = 1) flat in vec4 shape;
layout(location = 2) flat in vec4 radii;
layout(location = 3) flat in vec4 color;
layout(location = 4) flat in vec4 endColor;
layout(location = 5) flat in vec4 borderColor;
layout(location = 6) flat in vec4 sides;
layout(location = 7) flat in vec4 extra;
layout(location = 8) flat in float kind;

layout(location = 0) out vec4 fragColor;

const int QUAD = 0;
const int DASHED_QUAD = 1;
const int SHADOW = 2;
const int INSET_SHADOW = 3;
const int LINE = 4;
const int WAVE = 5;
const int GLYPH = 6;
const int PATH = 7;

const float TAU = 6.283185307;

// How much of a pixel is covered whose center is this far outside of an edge.
float coverage(float outside) {
    return clamp(0.5 - outside, 0.0, 1.0);
}

vec2 fromCenter(vec4 bounds) {
    return point - bounds.xy - bounds.zw * 0.5;
}

// The radius of the corner that is nearest.
float nearestRadius(vec2 offset, vec4 corners) {
    if (offset.x < 0.0) {
        return offset.y < 0.0 ? corners.x : corners.w;
    }
    return offset.y < 0.0 ? corners.y : corners.z;
}

// The distance to the outside edge, for a point relative to the center of the corner's circle.
float cornerDistance(vec2 fromCircle, float radius) {
    if (radius == 0.0) {
        return max(fromCircle.x, fromCircle.y);
    }
    return length(max(fromCircle, 0.0)) + min(max(fromCircle.x, fromCircle.y), 0.0) - radius;
}

float roundedDistance(vec4 bounds, vec4 corners) {
    vec2 offset = fromCenter(bounds);
    float radius = nearestRadius(offset, corners);
    return cornerDistance(abs(offset) - bounds.zw * 0.5 + radius, radius);
}

// The distance to an ellipse, positive inside. Close to the edge it is exact enough.
float ellipseDistance(vec2 at, vec2 size) {
    if (size.x <= 0.0 || size.y <= 0.0) {
        return -1.0;
    }
    return (1.0 - length(at / size)) * (size.x + size.y) * 0.5;
}

// `above` drawn over `below`; neither is multiplied by its alpha.
vec4 over(vec4 below, vec4 above) {
    float kept = below.a * (1.0 - above.a);
    float alpha = above.a + kept;
    if (alpha <= 0.0) {
        return vec4(0.0);
    }
    return vec4((above.rgb * above.a + below.rgb * kept) / alpha, alpha);
}

// The color, or the gradient's color here.
vec4 filling() {
    return mix(color, endColor, clamp(point.x * extra.x + point.y * extra.y + extra.z, 0.0, 1.0));
}

vec4 quad(bool dashed) {
    vec4 fill = filling();
    vec2 offset = fromCenter(shape);
    float radius = nearestRadius(offset, radii);
    vec2 border = vec2(offset.x < 0.0 ? sides.w : sides.y, offset.y < 0.0 ? sides.x : sides.z);
    // An edge without a border is moved outwards, or it would be antialiased.
    border = mix(border, vec2(-0.5), equal(border, vec2(0.0)));

    // Mirrored into the bottom right corner.
    vec2 fromCorner = abs(offset) - shape.zw * 0.5;
    vec2 fromCircle = fromCorner + radius;
    vec2 fromInner = fromCorner + border;
    float outer = cornerDistance(fromCircle, radius);
    float inner;
    if (fromCircle.x <= 0.0 || fromCircle.y <= 0.0) {
        inner = -max(fromInner.x, fromInner.y);
    } else if (fromInner.x > 0.0 || fromInner.y > 0.0) {
        inner = -1.0;
    } else if (border.x == border.y) {
        inner = -(outer + border.x);
    } else {
        inner = ellipseDistance(fromCircle, max(vec2(radius) - border, 0.0));
    }

    vec4 result = fill;
    if (max(inner, outer) < 0.5) {
        float alpha = coverage(inner);
        if (dashed) {
            // Dashes of twice the border's width, with gaps as wide as the border.
            bool horizontal = fromCircle.x < fromCircle.y;
            float along = horizontal ? point.x - shape.x : point.y - shape.y;
            float width = horizontal ? border.y : border.x;
            alpha *= coverage(mod(along, width * 3.0) - width * 2.0);
        }
        result = over(fill, vec4(borderColor.rgb, borderColor.a * alpha));
    }
    result.a *= coverage(outer);
    return result;
}

float erf(float x) {
    x = clamp(x, -10.0, 10.0) * 1.128379167;
    float xx = x * x;
    float y = x + (0.24295 + (0.03395 + 0.0104 * xx) * xx) * (x * xx);
    return y / sqrt(1.0 + y * y);
}

// Raph Levien's approximation of a blurred rounded rectangle.
// https://raphlinus.github.io/graphics/2020/04/21/blurred-rounded-rects.html
float blurred(float sigma) {
    float s = max(sigma * 1.414213562, 1e-6);
    float inverse = 1.0 / s;
    float minEdge = min(shape.z, shape.w);
    vec2 scaled = 0.5 * inverse * shape.zw;
    float delta = 1.25 * s * (exp(-scaled.x * scaled.x) - exp(-scaled.y * scaled.y));
    vec2 size = shape.zw + vec2(min(delta, 0.0), -max(delta, 0.0));

    vec2 offset = fromCenter(shape);
    float corner = nearestRadius(offset, radii);
    float innerRadius = min(length(vec2(corner, 1.15 * s)), 0.5 * minEdge);
    float radius = min(length(vec2(corner, 2.0 * s)), 0.5 * minEdge);
    float exponent = 2.0 * radius / innerRadius;
    float peak = 0.5 * erf(inverse * 0.5 * (max(size.x, size.y) - 0.5 * corner));

    vec2 at = abs(offset) - (size * 0.5 - radius);
    float outside = at.x > 0.0 && at.y > 0.0
        ? pow(pow(at.x, exponent) + pow(at.y, exponent), 1.0 / exponent)
        : max(at.x, 0.0) + max(at.y, 0.0);
    float edge = outside + min(max(at.x, at.y), 0.0) - radius;
    return peak * (erf(inverse * (minEdge + edge)) - erf(inverse * edge));
}

vec4 shadow(bool inset) {
    float alpha = extra.x > 0.0 ? blurred(extra.x) : coverage(roundedDistance(shape, radii));
    if (inset) {
        // Here these two are the bounds and corners of the element.
        alpha = (1.0 - alpha) * coverage(roundedDistance(borderColor, sides));
    }
    return vec4(color.rgb, color.a * alpha);
}

vec4 wave() {
    float height = shape.w;
    float frequency = TAU * extra.x / height;
    float amplitude = extra.x * 0.8 / height;
    float phase = (point.x - shape.x) / height * frequency;
    float slope = cos(phase) * amplitude * frequency;
    float outside = (point.y - shape.y - height * 0.5 - sin(phase) * amplitude * height)
        / sqrt(slope * slope + 1.0);
    return vec4(color.rgb, color.a * coverage(abs(outside) - extra.x * 0.5));
}

// Where a t^2 + b t + c is 0, for a curve that only goes in one direction.
float root(float a, float b, float c, float direction) {
    float divisor = b + direction * sqrt(max(b * b - 4.0 * a * c, 0.0));
    return divisor == 0.0 ? 0.0 : clamp(-2.0 * c / divisor, 0.0, 1.0);
}

// A path is what its outline winds around. As in GPUI, this follows Slug: it counts the curves
// that a ray to the left and one upwards cross. Those within half a pixel count in part.
//
// https://github.com/EricLengyel/Slug/blob/be3c13eb7d63f9e8aa5c583e42d92c374cb91d98/SlugPixelShader.hlsl
// Copyright (c) 2017 Eric Lengyel. Licensed under the MIT license.
vec4 path() {
    vec2 center = floor(point) + 0.5;
    // What is known is how the other curves wind around this point, seen along the ray to its left.
    vec2 reference = shape.xy;
    vec2 winding = vec2(sides.z);
    // How close the nearest crossing is.
    vec2 weight = vec2(0.0);

    int first = int(sides.x + 0.5) * 2;
    int end = first + int(sides.y + 0.5) * 2;
    for (int i = first; i < end; i += 2) {
        vec4 ends = texelFetch(Curves, i);
        vec2 from = ends.xy;
        vec2 to = ends.zw;
        // They are in order.
        if (min(from.x, to.x) >= center.x + 0.5) {
            break;
        }
        if (from.y >= center.y + 0.5) {
            continue;
        }
        vec3 curve = texelFetch(Curves, i + 1).xyz;
        vec2 a = curve.xy;
        vec2 b = to - from - a;

        float turn = curve.z;
        if (from.y <= center.y && center.y < to.y) {
            if (max(from.x, to.x) <= center.x - 0.5) {
                winding.x += turn;
            } else {
                float t = root(a.y, b.y, from.y - center.y, 1.0);
                float beyond = center.x - ((a.x * t + b.x) * t + from.x);
                winding.x += turn * coverage(-beyond);
                weight.x = max(weight.x, clamp(1.0 - 2.0 * abs(beyond), 0.0, 1.0));
            }
        }
        if (min(from.x, to.x) <= center.x && center.x < max(from.x, to.x)) {
            float direction = to.x > from.x ? 1.0 : -1.0;
            if (to.y <= center.y - 0.5) {
                winding.y -= turn * direction;
            } else {
                float t = root(a.x, b.x, from.x - center.x, direction);
                float beyond = center.y - ((a.y * t + b.y) * t + from.y);
                winding.y -= turn * direction * coverage(-beyond);
                weight.y = max(weight.y, clamp(1.0 - 2.0 * abs(beyond), 0.0, 1.0));
            }
        }

        // The other curves can only begin or end where one of these does. So what they are between
        // that point and here follows from the ends of these.
        for (int j = 0; j < 2; j++) {
            vec2 at = j == 0 ? from : to;
            float change = j == 0 ? turn : -turn;
            if (at.x <= reference.x) {
                winding.x -= change * (float(at.y <= center.y) - float(at.y <= reference.y));
            }
            if (at.y <= reference.y && at.x <= center.x) {
                winding.y += change;
            }
        }
    }

    // The nearer crossing knows better.
    float covered = max(
        abs(dot(winding, weight)) / max(weight.x + weight.y, 1.0 / 65536.0),
        min(abs(winding.x), abs(winding.y))
    );
    bool evenOdd = sides.w > 0.0;
    covered = evenOdd ? 1.0 - abs(1.0 - fract(covered * 0.5) * 2.0) : min(covered, 1.0);
    vec4 result = filling();
    result.a *= covered;
    return result;
}

// Nothing is around a sprite, whatever its neighbors in the texture are.
vec4 pixel(ivec2 at) {
    if (any(lessThan(at, ivec2(0))) || any(greaterThanEqual(at, ivec2(sides.zw)))) {
        return vec4(0.0);
    }
    return texelFetch(Sprites, ivec2(sides.xy) + at, 0);
}

vec4 sprite(vec2 at) {
    at -= 0.5;
    ivec2 first = ivec2(floor(at));
    vec2 part = at - floor(at);
    return mix(
        mix(pixel(first), pixel(first + ivec2(1, 0)), part.x),
        mix(pixel(first + ivec2(0, 1)), pixel(first + ivec2(1, 1)), part.x),
        part.y
    );
}

vec4 glyph() {
    vec3 at = vec3(point, 1.0);
    float covered = sprite(vec2(dot(shape.xyz, at), dot(radii.xyz, at))).a;
    float alpha = covered * (extra.x + 1.0) / (covered * extra.x + 1.0);
    alpha += alpha * (1.0 - alpha) * (extra.y * alpha + extra.z);
    return vec4(color.rgb, color.a * clamp(alpha, 0.0, 1.0));
}

vec4 image() {
    vec4 result = sprite((point - shape.xy) / shape.zw * sides.zw);
    if (extra.y > 0.0) {
        result.rgb = vec3(dot(result.rgb, vec3(0.2126, 0.7152, 0.0722)));
    }
    result.a *= extra.x * coverage(roundedDistance(shape, radii));
    return result;
}

void main() {
    vec4 result;
    switch (int(kind + 0.5)) {
        case QUAD: result = quad(false); break;
        case DASHED_QUAD: result = quad(true); break;
        case SHADOW: result = shadow(false); break;
        case INSET_SHADOW: result = shadow(true); break;
        case LINE: result = color; break;
        case WAVE: result = wave(); break;
        case GLYPH: result = glyph(); break;
        case PATH: result = path(); break;
        default: result = image(); break;
    }
    fragColor = vec4(result.rgb * result.a, result.a);
}
