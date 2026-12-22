shader_type canvas_item;
// Greys are concrete with ink on it: the darker the grey, the larger the dots. Colours are worn
// paint.
#include "res://assets/shaders/print.gdshaderinc"
varying vec2 p;
void vertex() {
	p = VERTEX;
}
void fragment() {
	vec4 c = COLOR;
	// Both noises of one place in the texture: `r` has twice the frequency of `noise2` there.
	vec2 wide = textureLod(grit, p * 0.018 / 32.0, 0.0).rg;
	vec2 close = textureLod(grit, p * 0.11 / 32.0, 0.0).rg;
	float big = wide.g;
	float coarse = close.g;
	float fine = fract(close.r * 61.0);
	vec3 ink = vec3(0.078, 0.071, 0.078);
	if (chroma(c.rgb) < 0.12) {
		float l = luma(c.rgb);
		float k = 0.78 + 0.34 * big + 0.2 * (coarse - 0.5) + 0.1 * (fine - 0.5);
		k -= 0.3 * step(0.80, close.r) * step(0.45, wide.r);
		vec3 stone = vec3(0.70, 0.685, 0.65) * k;
		float cover = clamp(1.0 - l / 0.64, 0.0, 1.0);
		float dots = rows(p, 9.0, DIAGONAL, cover * cover * 0.95 + 0.12 * cover * (big - 0.5));
		vec3 grey = mix(stone, ink, dots);
		// Nearly black is simply ink, with a few specks missing.
		float solid = smoothstep(0.30, 0.13, l);
		if (solid > 0.0) {
			float speck = step(0.9955, hash21(floor(p * 0.5)));
			grey = mix(grey, mix(ink, stone * 0.7, speck), solid);
		}
		// Pale things (edges, props) stay pale.
		c.rgb = mix(grey, c.rgb * (0.86 + 0.2 * k), smoothstep(0.66, 0.78, l));
	} else {
		float worn = smoothstep(0.62, 0.65, fbm(p * 0.07 + 11.0));
		c.rgb *= 0.9 + 0.16 * coarse + 0.08 * fine;
		c.rgb = mix(c.rgb, ink * 2.2, 0.7 * worn);
	}
	COLOR = vec4(contrast(c.rgb), c.a);
}
