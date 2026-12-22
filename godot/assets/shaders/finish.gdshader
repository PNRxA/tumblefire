shader_type canvas_item;
// A strip of the picture that has slipped, as on an old tape. Red of the vertices says how far, 0.5
// being not at all, and green how badly the colours come apart. See `style::finish::Finish`.
#include "res://assets/shaders/print.gdshaderinc"
uniform sampler2D screen : hint_screen_texture, repeat_disable, filter_linear;
varying flat vec2 slip;
void vertex() {
	slip = vec2(COLOR.r * 2.0 - 1.0, COLOR.g);
}
void fragment() {
	vec2 uv = SCREEN_UV;
	float take = floor(TIME * 24.0);
	float line = floor(uv.y * 270.0);
	// Not all lines are equally loose.
	uv.x += slip.x * 0.016 + slip.y * 0.006 * (hash21(vec2(line, take)) - 0.5);
	float split = 0.0015 + 0.0035 * slip.y;
	vec3 c;
	c.g = texture(screen, uv).g;
	c.r = texture(screen, uv - vec2(split, 0.0)).r;
	c.b = texture(screen, uv + vec2(split, 0.0)).b;
	// Dropouts.
	float at = hash21(vec2(line + 9.0, take));
	float dash = step(0.93, hash21(vec2(line, take + 3.0))) * step(at, uv.x) * step(uv.x, at + 0.09);
	c += 0.55 * dash * noise2(vec2(uv.x * 300.0, line));
	c = c * (1.0 - 0.18 * slip.y * step(0.5, fract(uv.y * 270.0))) + 0.05 * slip.y;
	COLOR = vec4(c, 1.0);
}
