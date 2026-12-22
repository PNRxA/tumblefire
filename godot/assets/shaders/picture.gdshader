shader_type canvas_item;
render_mode unshaded, blend_premul_alpha;
// A part of the arena that was drawn once, see `finish::Plate`. What is painted on nothing has its
// opacity in its colours already.
void fragment() {
	COLOR = textureLod(TEXTURE, UV, 0.0);
}
