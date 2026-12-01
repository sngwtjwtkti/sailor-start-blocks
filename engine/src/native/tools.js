"use strict";
// Anthropic tool definitions for the native engine tools (mirrors sailor-engine/engine-core/src/tools.rs).
const obj = (properties, required = []) => ({ type: "object", properties, required });
const str = d => ({ type: "string", description: d });
const TOOLS = [
  { name: "list_kits", description: "List game kits and which are working, partial or missing. Read first; never use a missing kit.", input_schema: obj({}) },
  { name: "read_kit_docs", description: "Read a kit's docs: rules, 2d or project-v2.", input_schema: obj({ kit: str("rules | 2d | project-v2") }, ["kit"]) },
  { name: "read_index", description: "Index of project files and the project hash.", input_schema: obj({}) },
  { name: "read_files", description: "Read project files by path.", input_schema: obj({ paths: { type: "array", items: { type: "string" } } }, ["paths"]) },
  { name: "check", description: "Validate the project; returns issues.", input_schema: obj({}) },
  { name: "patch_project", description: "Apply atomic patch ops (write_file, edit_file, delete_file, add_asset, add_entity, set_component, remove_component, move_entity, delete_entity). All or nothing.", input_schema: obj({ ops: { type: "array", items: { type: "object" } } }, ["ops"]) },
  { name: "write_file", description: "Write a whole project file.", input_schema: obj({ path: str("project path"), content: str("file text") }, ["path", "content"]) },
  { name: "edit_file", description: "Search/replace inside a project file.", input_schema: obj({ path: str("path"), search: str("exact text"), replace: str("new text") }, ["path", "search", "replace"]) },
  { name: "playtest", description: "Whole-game judge: finishable, safe, deterministic, fun checks. Pass the person's prompt.", input_schema: obj({ prompt: str("the person's idea") }) },
  { name: "screenshot", description: "Render a screenshot at a tick.", input_schema: obj({ ticks: { type: "integer" } }) },
  { name: "profile", description: "Frame-time profile against the 60 fps budget.", input_schema: obj({}) },
];
const FINISH = { name: "finish", description: "Call once the last playtest passed. Gives the person a short summary.", input_schema: obj({ summary: str("one or two plain sentences") }, ["summary"]) };
module.exports = { TOOLS, FINISH, ENGINE_TOOL_NAMES: TOOLS.map(t => t.name) };
