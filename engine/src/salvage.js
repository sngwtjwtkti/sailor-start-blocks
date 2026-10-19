"use strict";
// When Claude's answer is cut off mid-way, the files it finished writing are still complete JSON objects inside the
// partial tool input. They were already paid for, so they are kept; only the file that was cut needs to be sent again.

// Returns the complete objects of the top-level array `key` in a truncated JSON text, plus the path of the cut item.
function completeItems(json, key) {
  const text = String(json || "");
  const at = text.search(new RegExp('"' + key + '"\\s*:\\s*\\['));
  if (at < 0) return { items: [], cut: "" };
  let i = text.indexOf("[", at) + 1, depth = 0, start = -1, inStr = false, esc = false;
  const items = [];
  for (; i < text.length; i++) {
    const c = text[i];
    if (inStr) { if (esc) esc = false; else if (c === "\\") esc = true; else if (c === '"') inStr = false; continue; }
    if (c === '"') { inStr = true; continue; }
    if (c === "{") { if (depth === 0) start = i; depth++; }
    else if (c === "}") { depth--; if (depth === 0 && start >= 0) { try { items.push(JSON.parse(text.slice(start, i + 1))); } catch (e) {} start = -1; } }
    else if (c === "]" && depth === 0) return { items, cut: "" };
  }
  const tail = start >= 0 ? text.slice(start) : "";
  const m = tail.match(/"path"\s*:\s*"([^"]{1,120})"/);
  return { items, cut: m ? m[1] : "" };
}

// A cut-off write_files answer becomes a write_files of only its finished files (with more: true), or null.
function salvageWrite(partial) {
  if (!partial || partial.name !== "write_files") return null;
  const { items, cut } = completeItems(partial.json, "files");
  const files = items.filter(f => f && typeof f.path === "string" && typeof f.code === "string" && f.code.trim());
  if (!files.length) return null;
  return { use: { type: "tool_use", id: partial.id, name: "write_files", input: { files, more: true } }, cut };
}

module.exports = { completeItems, salvageWrite };
