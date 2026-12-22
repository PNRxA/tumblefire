shader_type canvas_item;
render_mode blend_disabled;
// What of the billboard never moves, made once for each map (see `billboard.gdshader`, which reads
// it). Upper half: walls and lips where the paper is torn, and how much of the paper they cover.
// Lower half: half of how much light there is, and creases.
#include "res://assets/shaders/print.gdshaderinc"
uniform vec4 paper : source_color = vec4(0.55, 0.45, 0.38, 1.0);
uniform vec4 tint : source_color = vec4(0.42, 0.40, 0.42, 1.0);
uniform vec4 lamp : source_color = vec4(1.0, 0.66, 0.25, 1.0);
// Which bits are torn off.
uniform float seed = 0.0;

void fragment() {
	// As in `finish::BILLBOARD`.
	bool below = UV.y >= 0.5;
	vec2 p = (vec2(UV.x, fract(UV.y * 2.0)) - 0.5) * vec2(2080.0, 1240.0);

	// Paste and rain ran down it, and there are lamps above.
	float run = fbm(vec2(p.x * 0.035, p.y * 0.0025 + 9.0));
	float light = 0.0;
	for (int i = 0; i < 3; i++) {
		vec2 d = p - vec2(-640.0 + 640.0 * float(i), -760.0);
		light += smoothstep(1.0, 0.0, abs(d.x) / max(d.y, 1.0)) * exp(-d.y * 0.0011);
	}
	vec3 lit = (1.0 - 0.16 * smoothstep(0.5, 0.72, run)) * (0.86 + 0.26 * light * mix(vec3(1.0), lamp.rgb, 0.45));

	// Sheets of 480 by 360, each printed on another day.
	vec2 sheet = vec2(480.0, 360.0);
	vec2 q = p + vec2(240.0 + 4.0 * noise2(p.yy * 0.02), 180.0 + 4.0 * noise2(p.xx * 0.02));
	vec2 id = floor(q / sheet);
	vec2 in_sheet = q - id * sheet;
	vec2 rim = min(in_sheet, sheet - in_sheet);
	float day = hash21(id + 5.0 + seed);
	float crease = fbm(p * 0.02);
	float stock = 0.90 + 0.14 * day + 0.12 * (crease - 0.5);
	stock *= 0.97 + 0.06 * noise2(p * vec2(0.9, 0.12));

	if (below) {
		// Overlaps: a shadow below, a pale lip.
		float seam = min(rim.x, rim.y);
		stock *= 1.0 - 0.22 * smoothstep(5.0, 0.0, seam);
		stock *= 1.0 + 0.11 * smoothstep(3.0, 5.0, seam) * smoothstep(9.0, 6.0, seam);
		COLOR = vec4(0.5 * stock * lit, crease);
	} else {
		// What is behind: blocks of 150 by 66.
		float coarse = fbm(p * 0.05);
		vec3 wall = tint.rgb * (0.58 + 0.34 * coarse + 0.12 * noise2(p * 0.9));
		float row = floor(p.y / 66.0);
		vec2 cell = vec2(p.x + mod(row, 2.0) * 75.0, p.y);
		vec2 b = abs(fract(cell / vec2(150.0, 66.0)) - 0.5) * vec2(150.0, 66.0);
		float joint = min(75.0 - b.x, 33.0 - b.y) + 1.6 * noise2(p * 0.2);
		wall *= 0.92 + 0.16 * hash21(floor(cell / vec2(150.0, 66.0)) + 9.0);
		wall *= mix(0.55, 1.0, smoothstep(1.0, 4.5, joint));

		// Torn off at the sides and at the corners of sheets, hardly ever in the middle.
		vec2 far = abs(p) / vec2(960.0, 540.0);
		float out_there = smoothstep(0.62, 1.05, max(far.x, far.y * 0.9));
		float corner = smoothstep(70.0, 0.0, length(rim)) * step(0.55, hash21(id * 3.0 + sign(in_sheet - sheet * 0.5)));
		float tear = 0.62 * noise2(p * 0.0065 + 31.0 + seed * 7.3) + 0.38 * noise2(p * 0.019 + 7.0 + seed * 3.1) + 0.05 * noise2(p * 0.12) + 0.36 * out_there + 0.10 * corner - 0.10;
		float gone = smoothstep(0.900, 0.908, tear);
		float lip = smoothstep(0.882, 0.888, tear + 0.02 * (noise2(p * 0.08) - 0.5)) * (1.0 - gone);
		vec3 pale = mix(paper.rgb * stock, vec3(0.86, 0.82, 0.74), 0.30);
		wall *= 1.0 - 0.45 * smoothstep(0.95, 0.90, tear);
		COLOR = vec4(mix(pale, wall, gone) * lit, max(lip, gone));
	}
}
