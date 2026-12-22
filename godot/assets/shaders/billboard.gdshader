shader_type canvas_item;
// The scenery becomes a billboard: sheets of cheap paper, two inks, pasted on a block wall. Paper
// stays pale enough for anything in front of it, and never as colourful as a player.
#include "res://assets/shaders/print.gdshaderinc"
uniform sampler2D screen : hint_screen_texture, repeat_disable, filter_linear;
uniform vec4 paper : source_color = vec4(0.55, 0.45, 0.38, 1.0);
uniform vec4 ink : source_color = vec4(0.2, 0.15, 0.14, 1.0);
uniform vec4 lamp : source_color = vec4(1.0, 0.66, 0.25, 1.0);
// Light, creases and torn bits, from `paste.gdshader`.
uniform sampler2D paste : repeat_disable, filter_linear;
uniform float lo = 0.1;
uniform float hi = 0.6;
varying vec2 p;
void vertex() {
	p = VERTEX;
}
float tone_at(vec2 uv) {
	return clamp((luma(texture(screen, uv).rgb) - lo) / max(hi - lo, 0.05), 0.0, 1.0);
}
void fragment() {
	vec3 src = texture(screen, SCREEN_UV).rgb;
	// Skies are darkest at the top, where the players' names are.
	float lift = 0.45 * smoothstep(80.0, -520.0, p.y);
	float tone = clamp((luma(src) - lo) / max(hi - lo, 0.05), 0.0, 1.0);
	float t = min(tone + lift, 1.0);
	float step_t = floor(smoothstep(0.12, 0.92, t) * 5.0 + 0.5) / 5.0;

	vec2 at = (p / vec2(2080.0, 1240.0) + 0.5) * vec2(1.0, 0.5);
	vec4 torn = textureLod(paste, at, 0.0);
	vec4 light = textureLod(paste, at + vec2(0.0, 0.5), 0.0);
	float crease = light.a;
	vec3 stock = paper.rgb;
	vec3 dark = mix(ink.rgb, paper.rgb, 0.22);
	vec3 c = mix(mix(dark, stock, 0.12), stock, step_t);
	// Dots only between the lightest and the darkest, and only just visible.
	float mid = smoothstep(0.98, 0.62, t) * smoothstep(-0.2, 0.3, t);
	c = mix(c, dark, 0.30 * rows(p, 10.0, DIAGONAL, 0.42 * mid + 0.10 * (crease - 0.5)));
	// The second ink, where the scenery is lit.
	float warm = clamp((src.r - src.b) * 2.2 - 0.45, 0.0, 1.0) * smoothstep(0.5, 1.0, t) * smoothstep(-160.0, 260.0, p.y);
	c = mix(c, lamp.rgb * 0.78, 0.60 * rows(p + 3.0, 12.0, vec2(0.9664, 0.2571), warm * 0.8));
	vec2 px = 1.6 * SCREEN_PIXEL_SIZE;
	float edge = abs(tone_at(SCREEN_UV + vec2(px.x, 0.0)) - tone) + abs(tone_at(SCREEN_UV + vec2(0.0, px.y)) - tone);
	c = mix(c, dark, 0.75 * smoothstep(0.03, 0.10, edge));
	c = mix(c * light.rgb * 2.0, torn.rgb, torn.a);
	COLOR = vec4(contrast(c), 1.0);
}
