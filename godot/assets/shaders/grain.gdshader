shader_type canvas_item;
// What lies over everything as long as the picture is not damaged: grain and darker corners. It
// only covers what is below, as reading that would cost a copy of the whole screen.
uniform sampler2D grit : repeat_enable, filter_nearest;
uniform bool calm = false;
void fragment() {
	// White noise: neighbouring pixels are taken from places far apart in the texture.
	vec2 at = floor(UV * vec2(1440.0, 810.0));
	at += calm ? 0.0 : floor(TIME * 8.0) * 37.0;
	float grain = fract(textureLod(grit, at * vec2(0.3711, 0.2263), 0.0).r * 43.0) - 0.5;
	vec2 q = UV - 0.5;
	float dark = 0.22 * dot(q, q);
	float g = grain * (calm ? 0.026 : 0.045);
	COLOR = vec4(vec3(step(0.0, g - dark)), abs(g - dark));
}
