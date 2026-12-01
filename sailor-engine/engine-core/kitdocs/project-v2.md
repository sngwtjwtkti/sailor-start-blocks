# Project v2 (folder) - how you edit a game
Files: sailor.project.json, scenes/<id>.json, prefabs/<id>.json, data/{vars,rules,machines,spawners,strings,game}.json, ui/hud.json, assets.json, scripts/*.luau (stored, NOT executed yet), playtests/*.json.
Prefab = a template of the rules kit. Scene entity = {name, prefab, components:{transform:{position:[x,y,z]}}, count?, spacing?}. Only the start scene runs.
Edit with patch_project ops: write_file, edit_file(search must match once), delete_file, add_asset(id,source,license,sha256), add_entity, set_component, remove_component, move_entity, delete_entity. A batch is atomic: if any new error appears nothing changes.
Components marked not-implemented in `list_kits` are accepted by the schema but no engine system runs them yet: do not rely on them.
