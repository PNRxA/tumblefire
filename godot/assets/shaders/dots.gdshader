shader_type canvas_item;
// Tinted areas of the arena, printed: how opaque a vertex is says how much of the area its dots
// cover. Water, light of the hill, zones and the haze above pits.
varying vec2 p;
const float CELL = 11.0;
void vertex() {
	p = VERTEX;
}
void fragment() {
	// Rows at 45 degrees.
	vec2 q = vec2(p.x + p.y, p.y - p.x) * (0.70711 / CELL);
	vec2 d = fract(q) - 0.5;
	float r2 = min(COLOR.a, 0.95) * 0.36;
	COLOR.a = 0.78 * smoothstep(r2 + 0.05, r2 - 0.05, dot(d, d) + 0.03) * step(0.02, COLOR.a);
}
