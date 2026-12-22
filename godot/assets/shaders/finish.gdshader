shader_type canvas_item;
// The last pass over everything: print grain and darker corners, always; tape damage only while
// `damage` is above 0. `calm` is the accessibility setting "reduce screen effects": still grain,
// and nothing that jumps.
#include "res://assets/shaders/print.gdshaderinc"
uniform sampler2D screen : hint_screen_texture, repeat_disable, filter_linear;
uniform float damage = 0.0;
uniform bool calm = false;
void fragment() {
	vec2 p = UV * vec2(1920.0, 1080.0);
	vec2 uv = SCREEN_UV;
	float take = floor(TIME * 24.0);
	vec3 c;
	if (damage > 0.01) {
		float line = floor(UV.y * 270.0);
		// A few bands slip sideways, the picture between them stays put.
		float band = smoothstep(0.80 - 0.16 * damage, 0.90, noise2(vec2(UV.y * 11.0, take * 0.7)));
		// Names, health and buttons along the edges stay readable.
		band *= smoothstep(0.42, 0.30, abs(UV.y - 0.5));
		uv.x += damage * band * 0.012 * (hash21(vec2(line, take)) - 0.5);
		float split = damage * (0.0011 + 0.0036 * band);
		c.g = texture(screen, uv).g;
		c.r = texture(screen, uv - vec2(split, 0.0)).r;
		c.b = texture(screen, uv + vec2(split, 0.0)).b;
		float dash = step(1.0 - 0.012 * damage, hash21(vec2(line, take + 3.0)));
		float at = hash21(vec2(line + 9.0, take));
		c += dash * step(at, UV.x) * step(UV.x, at + 0.07) * 0.6 * noise2(vec2(UV.x * 300.0, line));
		c *= 1.0 - 0.16 * damage * (0.5 + 0.5 * cos(UV.y * 540.0 * 6.28318));
		c += band * damage * 0.07 * hash21(floor(p * 0.4) + take);
	} else {
		c = texture(screen, uv).rgb;
	}
	float l = luma(c);
	c = mix(c, c * c * (3.0 - 2.0 * c), 0.35);
	float grain = hash21(floor(p * 0.75) + (calm ? 0.0 : floor(TIME * 8.0) * 13.0)) - 0.5;
	c += grain * (calm ? 0.02 : 0.038) * (1.0 - 0.4 * l);
	vec2 q = UV - 0.5;
	c *= 1.0 - 0.22 * dot(q, q);
	COLOR = vec4(c, 1.0);
}
