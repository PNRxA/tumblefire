// Noise and print helpers for everything that looks printed, poured or worn.
//
// The noise comes out of a texture that `style::finish` makes once (four octaves computed for every
// pixel are too much for small GPUs): red is smooth noise with one bump per unit, green four
// octaves of it. Every material that is made with `style::finish::material` has it.
uniform sampler2D grit : repeat_enable, filter_linear;
float hash21(vec2 p) {
	vec3 q = fract(vec3(p.xyx) * 0.1031);
	q += dot(q, q.yzx + 33.33);
	return fract((q.x + q.y) * q.z);
}
float noise2(vec2 p) {
	return textureLod(grit, p / 64.0, 0.0).r;
}
float fbm(vec2 p) {
	return textureLod(grit, p / 32.0, 0.0).g;
}
float luma(vec3 c) {
	return dot(c, vec3(0.3, 0.59, 0.11));
}
float chroma(vec3 c) {
	return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
}
// The curve that every print goes through: darks are deeper, lights lighter.
vec3 contrast(vec3 c) {
	return mix(c, c * c * (3.0 - 2.0 * c), 0.35);
}
// 1 inside the dot. `cover` is the share of the paper that gets ink. `turn` is the cosine and the
// sine of the angle of the rows.
const vec2 DIAGONAL = vec2(0.70711, 0.70711);
float rows(vec2 p, float cell, vec2 turn, float cover) {
	vec2 q = vec2(turn.x * p.x - turn.y * p.y, turn.y * p.x + turn.x * p.y) / cell;
	float d = length(fract(q) - 0.5);
	float r = sqrt(clamp(cover, 0.0, 1.0) / 3.14159) * 1.12;
	return (1.0 - smoothstep(r - 0.07, r + 0.07, d)) * step(0.015, cover);
}
float halftone(vec2 p, float cell, float angle, float cover) {
	return rows(p, cell, vec2(cos(angle), sin(angle)), cover);
}
