#include "camera.glsl"

// What the screen shows without the ring
uniform sampler2D Screen;

layout(location = 0) in vec4 color;
layout(location = 1) in vec3 viewPosition;
layout(location = 2) in vec3 viewNormal;
layout(location = 3) flat in float reflectivity;

layout(location = 0) out vec4 fragColor;

vec2 onScreen(vec3 position) {
    vec4 clip = Projection * vec4(position, 1.0);
    return clip.xy / clip.w * 0.5 + 0.5;
}

void main() {
    vec3 normal = normalize(viewNormal);
    vec3 toEye = normalize(-viewPosition);
    vec3 reflected = reflect(-toEye, normal);

    vec2 here = onScreen(viewPosition);
    vec2 there = onScreen(viewPosition + reflected * length(viewPosition) * 0.1);
    vec3 mirrored = texture(Screen, clamp(here + (there - here) * 3.0, 0.0, 1.0)).rgb;
    vec3 chrome = mirrored * mirrored * 1.6 + 0.08;

    float facing = max(dot(normal, toEye), 0.0);
    float fresnel = pow(1.0 - facing, 3.0);
    float highlight = pow(max(dot(reflected, normalize(vec3(-0.4, 0.8, 0.45))), 0.0), 40.0);

    vec3 shaded = mix(color.rgb * (0.3 + 0.7 * facing), chrome, reflectivity);
    fragColor = vec4(mix(shaded, color.rgb, fresnel) + highlight, color.a);
}
