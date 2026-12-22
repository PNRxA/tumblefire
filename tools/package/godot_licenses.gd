# Writes the licence of Godot and of what it contains.
extends SceneTree

func _init() -> void:
	var out := FileAccess.open(OS.get_cmdline_user_args()[0], FileAccess.WRITE)
	out.store_line("Tumblefire runs on the Godot Engine, https://godotengine.org\n")
	out.store_line(Engine.get_license_text())
	out.store_line("\nGodot contains the following components.\n")
	for component in Engine.get_copyright_info():
		out.store_line(component.name)
		for part in component.parts:
			for line in part.copyright:
				out.store_line("    (c) " + line)
			out.store_line("    License: " + part.license)
	var texts := Engine.get_license_info()
	for id in texts:
		out.store_line("\n" + "=".repeat(80) + "\n" + id + "\n" + "-".repeat(80))
		out.store_line(texts[id])
	quit()
