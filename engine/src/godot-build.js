'use strict';
// Builds produce Godot web games: when a build's game is still exactly the compiled GameProject
// (engine "godot-4"), publish compiles it to Godot, exports it headless and publishes the shared-engine
// bundle. Any failure (no Godot binary, export error, edited code) keeps the Studio version. Never throws.
const crypto = require('crypto');
const { publishGodotWeb } = require('./godot-publish');

const projects = new Map(); // sha256(compiled Studio code) -> GameProject
const key = (code) => crypto.createHash('sha256').update(String(code)).digest('hex');
function remember(project, code) { if (project && project.engine === 'godot-4') { projects.set(key(code), project); if (projects.size > 200) projects.delete(projects.keys().next().value); } }

// Restart-proof: the GameProject travels inside the code (and so inside every checkpoint) as a last-line marker
// bound to the hash of the code above it. Any edit changes the hash, so edited games keep the Studio version.
const MARK = '// @sailor-project ';
function withProject(project, code) {
  if (!project || project.engine !== 'godot-4') return code;
  remember(project, code);
  return code + '\n' + MARK + key(code) + ' ' + Buffer.from(JSON.stringify(project)).toString('base64') + '\n';
}
function fromMarker(s) {
  const i = s.lastIndexOf('\n' + MARK); if (i < 0) return null;
  const line = s.slice(i + 1 + MARK.length).trim(); const [h, b64] = line.split(' ');
  if (!h || !b64 || /\s/.test(line.slice(h.length + 1 + b64.length))) return null;
  const body = s.slice(0, i);
  if (key(body) !== h) return null;
  try { const p = JSON.parse(Buffer.from(b64, 'base64').toString('utf8')); return p && p.engine === 'godot-4' ? p : null; } catch (_) { return null; }
}

/** The GameProject behind a game's JS, only if the code is still exactly what Sailor compiled. */
function projectFor(js) {
  const s = String(js || '');
  const parts = s.split(/^\/\/ @file [^\n]*\n/m).filter((x) => x.trim());
  for (const c of [s, ...(parts.length === 1 ? [parts[0], parts[0].replace(/\n$/, '')] : [])]) { const p = projects.get(key(c)) || fromMarker(c.replace(/\n?$/, '\n').replace(/\n+$/, '')); if (p) return p; }
  return null;
}

// Fail closed: a Godot game is published ONLY as Godot. If it cannot be packaged the build stops instead of
// silently shipping the web copy. Non-project (legacy code) games return null and keep their existing bundle.
class GodotPublishError extends Error { constructor(m) { super(m); this.userFacing = true; } }
async function publishGodotIfProject({ db, js, owner, game, version, title, log = console, exporter }) {
  const project = projectFor(js);
  if (!project) return null;
  const { exportProject } = require('./godot-qa');
  const ex = await exportProject(project, exporter ? { exporter } : {});
  if (!ex.ok) { log.warn('godot export failed; not publishing', ex.error); throw new GodotPublishError("Sailor couldn't package this game on its Godot engine, so it wasn't published. Your saved work is safe; tap Try again."); }
  // Stadium (football) games play landscape like AAA mobile football; the player shell asks phones to rotate.
  const orientation = (project.scenes || []).some((s) => s && s.stadium) ? 'landscape' : undefined;
  try { return await publishGodotWeb(db, ex.dir, { owner, game, version, title, orientation }); }
  catch (e) { log.warn('godot publish failed', e.message); throw new GodotPublishError("Sailor couldn't upload the Godot version of this game. Your saved work is safe; tap Try again."); }
}

module.exports = { withProject, fromMarker, remember, projectFor, publishGodotIfProject, GodotPublishError };
