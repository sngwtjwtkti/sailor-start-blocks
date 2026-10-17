"use strict";
// Registry of every game type Sailor can build. Adding a genre = one new module with this contract:
// { id, label, blurb, schema, designerNotes, grantTypes, modules, needsFactCheck?, prepare(raw, id), qa(browser, html, spec) }
const GENRES = {
  idle: require("./idle.js"),
  match3: require("./match3.js"),
  runner: require("./runner.js"),
  quiz: require("./quiz.js"),
  open: require("./open.js")
};
const IDS = Object.keys(GENRES);
IDS.forEach(id => {
  const g = GENRES[id];
  ["id", "label", "blurb", "schema", "designerNotes", "modules", "prepare", "qa"].forEach(k => { if (!g[k]) throw new Error("genre " + id + " is missing " + k); });
});
module.exports = { GENRES, IDS, get: id => GENRES[id] || null };
