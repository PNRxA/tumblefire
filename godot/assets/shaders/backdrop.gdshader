shader_type canvas_item;
render_mode unshaded, blend_disabled;
// The same for what covers everything: there is nothing below that could show through.
void fragment() {
	COLOR = vec4(textureLod(TEXTURE, UV, 0.0).rgb, 1.0);
}
