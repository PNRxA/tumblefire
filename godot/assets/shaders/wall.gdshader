shader_type canvas_item;
// Drawn once, see `finish::Baked`. A block wall with what is left of a hundred posters.
#include "res://assets/shaders/print.gdshaderinc"
void fragment() {
	vec2 p = UV * vec2(1920.0, 1080.0);
	float coarse = fbm(p * 0.04);
	vec3 c = vec3(0.47, 0.445, 0.44) * (0.62 + 0.4 * coarse + 0.12 * noise2(p * 0.9));
	float row = floor(p.y / 72.0);
	vec2 cell = vec2(p.x + mod(row, 2.0) * 80.0, p.y);
	vec2 q = abs(fract(cell / vec2(160.0, 72.0)) - 0.5) * vec2(160.0, 72.0);
	float joint = min(80.0 - q.x, 36.0 - q.y) + 2.0 * noise2(p * 0.2);
	c *= 0.9 + 0.2 * hash21(floor(cell / vec2(160.0, 72.0)));
	c *= mix(0.45, 1.0, smoothstep(1.0, 5.0, joint));
	// Three generations of posters, each torn down badly.
	for (int i = 0; i < 3; i++) {
		float n = float(i);
		vec2 size = vec2(330.0 + 70.0 * n, 440.0 - 60.0 * n);
		vec2 s = p + vec2(137.0 * n + 60.0, 210.0 * n + 40.0);
		s.y += 90.0 * hash21(vec2(floor(s.x / size.x), n));
		vec2 id = floor(s / size);
		vec2 at = s - id * size;
		vec2 rim = min(at, size - at);
		float h = hash21(id + n * 17.0);
		float keep = 0.7 * noise2(p * 0.006 + n * 23.0) + 0.3 * noise2(p * 0.02 + n) + 0.04 * noise2(p * 0.12) + 0.75 * (h - 0.5);
		keep -= 0.4 * smoothstep(14.0, 0.0, min(rim.x, rim.y));
		float on = smoothstep(0.600, 0.606, keep);
		float lip = on * smoothstep(0.622, 0.617, keep + 0.012 * noise2(p * 0.1));
		vec3 stock = mix(vec3(0.62, 0.56, 0.46), vec3(0.50, 0.47, 0.44), h);
		float hue = hash21(id * 1.7 + n + 3.0);
		if (hue > 0.72) {
			stock = vec3(0.56, 0.44, 0.22);
		} else if (hue < 0.2) {
			stock = vec3(0.47, 0.25, 0.30);
		}
		stock *= 0.86 + 0.22 * coarse;
		float pic = 0.5 + 0.5 * sin(at.y * 0.02 + h * 40.0) * sin(at.x * 0.017 + h * 9.0);
		stock = mix(stock, vec3(0.13, 0.115, 0.12), 0.5 * halftone(p, 11.0, 0.785, 0.62 * pic * pic));
		c *= 1.0 - 0.35 * smoothstep(0.55, 0.60, keep) * (1.0 - on);
		c = mix(c, mix(stock, vec3(0.80, 0.76, 0.68), 0.6 * lip), on);
	}
	float run = fbm(vec2(p.x * 0.03, p.y * 0.002 + 9.0));
	c *= 1.0 - 0.35 * smoothstep(0.5, 0.7, run) * smoothstep(1000.0, 0.0, p.y);
	float lamp = 0.0;
	for (int i = 0; i < 3; i++) {
		vec2 d = p - vec2(330.0 + 640.0 * float(i), -130.0);
		lamp += smoothstep(0.95, 0.0, abs(d.x) / max(d.y, 1.0)) * exp(-d.y * 0.0011);
	}
	c = c * 0.42 + c * vec3(1.0, 0.76, 0.45) * lamp * 0.85;
	COLOR = vec4(c, 1.0);
}
