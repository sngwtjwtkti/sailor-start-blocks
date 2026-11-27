"use strict";
// The Sailor build loop. A game is only shown to the person after it passes every playtest check
// and the art-director review (and, for quizzes, a blind fact-check). Otherwise Sailor fixes it and tries again.
const { GENRES } = require("./genres");
const { assemble, COMMON_MODULES } = require("./assemble.js");
const { prepareArt } = require("./assets");
const { buildOpenGame } = require("./open/agent.js");
const FOUNDRY = require("./foundry/resolve.js");
const { statusSentence } = require("./status.js");
const { loadCheckpoint, codeSize } = require("./recovery.js");
const { saveThumbnail } = require("./thumbnail.js");
const { loadReferenceImages, ReferenceUnavailableError } = require("./reference-images.js");

const { ENGINE_VERSION } = require("./release.js");
const MAX_ATTEMPTS = Number(process.env.SAILOR_MAX_ATTEMPTS || 3);
const PASS_SCORE = 7, SHIP_FLOOR = 6, MIN_QUESTIONS = 20;
// Must match STEPS in the app: progress = number of finished steps.
// 0 Reading your idea · 1 Designing the game · 2 Balancing the economy · 3 Assembling from the library · 4 Playtesting on 3 screen sizes · 5 Reviewing the look · 6 Ready to play

class UserFacingError extends Error { constructor(m) { super(m); this.userFacing = true; } }
const qkey = q => JSON.stringify([q.q, q.options, q.answer]);

async function runBuild(buildId, ctx) {
  const { db, claude } = ctx;
  if (process.env.SAILOR_LEGACY_BUILD_ENGINE !== "true") {
    const queued = await db.one("builds", "id=eq." + db.q(buildId) + "&select=id,game_id,message_id");
    if (!queued) return { skipped: true };
    const moved = await db.update("builds", "id=eq." + db.q(buildId) + "&status=eq.queued", {
      status: "paused", paused_at: new Date().toISOString(), error: "LEGACY_ENGINE_RETIRED"
    });
    if (!moved.length) return { skipped: true };
    const versions = await db.list("game_versions", "game_id=eq." + db.q(queued.game_id) + "&select=version&limit=1");
    await db.update("games", "id=eq." + db.q(queued.game_id) + "&status=eq.building", { status: versions.length ? "ready" : "failed" });
    await db.update("messages", "id=eq." + db.q(queued.message_id), {
      state: "paused", progress: 0,
      content: "Sailor's previous game-generation engine has been retired. Your project and previous versions are preserved. New generations are temporarily unavailable; please do not retry until the Rust Sailor Engine is enabled."
    });
    return { paused: true, reason: "LEGACY_ENGINE_RETIRED" };
  }
  const build = await ctx.db.claim(buildId, ctx.workerId || "worker");
  if (!build) return { skipped: true };
  // Every Claude call in this build is metered against the creator's wallet.
  const meter = {
    begin: (model, est, maxOut) => db.rpc("meter_begin", { _build: buildId, _model: model, _in_est: est, _max_out: maxOut }),
    end: (hold, model, u) => db.rpc("meter_end", { _build: buildId, _hold: hold, _model: model, _in: u.input_tokens || 0, _out: u.output_tokens || 0, _cw: u.cache_creation_input_tokens || 0, _cr: u.cache_read_input_tokens || 0 })
  };
  // The owner can tap Stop: checked every 3s, Sailor stops before its next Claude call and saves everything.
  // A worker shutting down (redeploy) hands the build to the next worker the same way, invisibly to the person.
  let polling = false;
  const stopPoll = setInterval(async () => {
    if (polling) return;
    polling = true;
    try {
      if (ctx.draining && ctx.draining()) { meter.handoff = true; meter.stopped = true; }
      const rows = await db.update("builds", "id=eq." + db.q(buildId) + "&status=eq.running&worker=eq." + db.q(build.worker), { heartbeat_at: new Date().toISOString() });
      if (!rows.length) {
        // The owner's Stop pauses the build in the database instantly; this worker just saves its checkpoint.
        const now = await db.one("builds", "id=eq." + db.q(buildId) + "&select=status,stop_requested,worker").catch(() => null);
        if (now && now.status === "paused" && now.stop_requested && now.worker === build.worker) meter.ownerStopped = true;
        else meter.leaseLost = true;
        meter.stopped = true;
      }
      else if (rows[0].stop_requested) meter.stopped = true;
    } catch (e) { (ctx.log || console).warn("Worker lease check failed; retrying in 3s", e.message); }
    finally { polling = false; }
  }, 3000);
  meter.stopped = !!build.stop_requested;
  const t0 = Date.now();
  try { return await claude.withMeter(meter, () => runMetered(build, buildId, { ...ctx, meter })); }
  finally { clearInterval(stopPoll);
    await db.rpc("meter_compute", { _build: buildId, _seconds: Math.round((Date.now() - t0) / 1000) }).catch(e => (ctx.log || console).warn("compute charge failed", e.message));
    await db.rpc("meter_release", { _build: buildId }).catch(() => {});
  }
}

async function runMetered(build, buildId, { db, claude, browser, log = console, meter = {} }) {
  const t0 = Date.now();
  const game = await db.one("games", "id=eq." + db.q(build.game_id));
  const msg = "id=eq." + db.q(build.message_id);
  let progress = 0;
  let phaseNote = "", phaseAt = Date.now(), stopped = false, writes = Promise.resolve();
  const emit = () => {
    if (meter.leaseLost) return writes; // another worker owns this build now; never overwrite its status
    const row = { progress, content: statusSentence(progress, phaseNote, Math.floor((Date.now() - phaseAt) / 1000)), state: "running" };
    writes = writes.then(() => db.update("messages", msg, row)).catch(e => log.warn("progress update failed", e.message));
    return writes;
  };
  const step = async (p, note) => { progress = p; phaseNote = note || ""; phaseAt = Date.now(); await emit(); };
  // Live detail inside a step (streamed code sections, playtest actions). Shown on the next heartbeat; no extra writes, no AI calls.
  const say = note => { if (note) phaseNote = String(note).slice(0, 220); };
  const heartbeat = setInterval(() => { if (!stopped) emit(); }, 3000);
  const stopStatus = async () => { stopped = true; clearInterval(heartbeat); await writes; };
  const usage = { input_tokens: 0, output_tokens: 0 };
  const track = r => { usage.input_tokens += r.usage.input_tokens || 0; usage.output_tokens += r.usage.output_tokens || 0; return r.input; };

  let genre, resume = null;
  try {
    if (!game) throw new UserFacingError("This game was deleted.");
    await step(1);
    const prevRows = await db.list("game_versions", "game_id=eq." + db.q(game.id) + "&select=version,manifest&order=version.desc&limit=1");
    const prev = prevRows[0] || null;
    const prevSpec = prev && prev.manifest && prev.manifest.spec;

    // 0. which kind of game? Existing games keep their type; new ones are routed by Claude.
    resume = null;
    {
      const recovered = await loadCheckpoint(db, build);
      const cp = recovered && recovered.checkpoint;
      if (cp && cp.genre) {
        genre = GENRES[cp.genre] || GENRES.idle; resume = cp.open || null;
        const recorded = await db.rpc("record_checkpoint_recovery", { _build: buildId, _worker: build.worker, _path: recovered.checkpointPath, _source: recovered.sourceBuildId, _round: resume?.round || null, _parts: resume?.parts || null, _bytes: codeSize(cp) });
        if (recorded === false) { meter.leaseLost = true; throw new claude.StopError(); }
        log.info("build", buildId, "resuming from checkpoint", recovered.checkpointPath, "round", resume && resume.round);
      }
    }
    try { meter.referenceImages = await loadReferenceImages(db, build); }
    catch (e) { log.warn('Reference image read failed; preserving the saved build'); throw new ReferenceUnavailableError(); }
    if (genre) {}
    else if (prevSpec) genre = GENRES[prevSpec.genre || "idle"] || GENRES.idle;
    else if (meter.referenceImages.length) genre = GENRES.open;
    else {
      const rt = track(await claude.route(game.prompt, build.request));
      if (rt.genre === "decline") throw new UserFacingError(rt.note_for_user || "Sailor can't build this one. Try a different idea.");
      genre = GENRES[rt.genre] || GENRES.idle;
      log.info("build", buildId, "routed to", genre.id, "-", rt.reason);
    }

    // Generated 3D models: wallet-held before each provider call, charged once, vaulted and reused forever after.
    const vault = FOUNDRY.storageVault(db);
    const foundry = {
      hydrate: js => FOUNDRY.hydrate(js, vault),
      resolve: (project, sayFn) => FOUNDRY.resolveProject(project, { vault, log, say: sayFn || say, meter: {
        begin: async (provider, op) => { if (meter.stopped) throw new claude.StopError(); return db.rpc("meter_asset_begin", { _build: buildId, _provider: provider, _op: op }); },
        end: (hold, provider, op) => db.rpc("meter_asset_end", { _build: buildId, _hold: hold, _provider: provider, _op: op }),
        release: () => db.rpc("meter_release", { _build: buildId }) } })
    };
    let best = null;
    if (genre.open) {
      const cpPath = game.owner_id + "/" + game.id + "/checkpoints/" + buildId + ".json";
      let cpLinked = build.checkpoint_path === cpPath;
      const save = async st => {
        await db.upload("game-builds", cpPath, JSON.stringify({ genre: genre.id, image_ids: build.image_ids || [], open: st }), "application/json");
        if (!cpLinked) { await db.update("builds", "id=eq." + db.q(buildId), { checkpoint_path: cpPath }); cpLinked = true; }
      };
      const out = await buildOpenGame({ prompt: game.prompt, request: build.request, prevSpec, gameId: game.id, claude, browser, log, step, say, track, resume, save, foundry });
      best = { spec: out.spec, notes: out.notes, qa: out.qa, rev: out.rev, min: Math.min.apply(null, Object.values(out.rev.scores)), attempt: out.rounds, art: {}, artMeta: [], remaining: out.remaining || [] };
    } else {
      // 1. design
      let raw = build.request && prevSpec
        ? track(await claude.designEdit(genre.id, game.prompt, prevSpec, build.request))
        : track(await claude.designNew(genre.id, build.request ? game.prompt + "\n\nAlso: " + build.request : game.prompt));
      if (raw.fit === "decline") throw new UserFacingError(raw.fit_note || "Sailor can't build this one. Try a different idea.");
      await step(2);

      // 2. deterministic gate (schema, palette contrast, balance simulation) + blind fact-check for quizzes
      const factCache = new Map();
      async function rejected(spec) {
        const qs = spec.game.questions, fresh = qs.filter(q => !factCache.has(qkey(q)));
        if (fresh.length) {
          const r = track(await claude.factCheck(spec.game.topic, fresh.map(q => ({ q: q.q, options: q.options }))));
          const by = {}; (r.answers || []).forEach(a => { by[a.i] = a; });
          fresh.forEach((q, i) => {
            const a = by[i], good = !!a && a.confidence === "sure" && a.answer === q.answer;
            factCache.set(qkey(q), { good, issue: a ? (a.issue || (a.answer !== q.answer ? "the fact-checker chose a different answer" : "")) : "no answer returned" });
          });
        }
        return qs.filter(q => !factCache.get(qkey(q)).good).map(q => ({ k: qkey(q), q: q.q, issue: factCache.get(qkey(q)).issue }));
      }
      async function settle(rawSpec) {
        let r = rawSpec;
        for (let round = 0; round < 4; round++) {
          const prep = genre.prepare(r, game.id);
          if (!prep.ok || !genre.needsFactCheck) return { raw: r, prep };
          const bad = await rejected(prep.spec);
          if (!bad.length) return { raw: r, prep };
          log.info("build", buildId, "fact-check rejected", bad.length, "of", prep.spec.game.questions.length);
          await step(2, "Double-checking the facts");
          const badSet = new Set(bad.map(b => b.k));
          r = JSON.parse(JSON.stringify(r));
          r.game.questions = r.game.questions.filter(q => !badSet.has(qkey(q)));
          if (r.game.questions.length < MIN_QUESTIONS) {
            const want = 30 - r.game.questions.length;
            r = track(await claude.repair(genre.id, game.prompt, r, ["Our fact-check rejected " + bad.length + " questions, so only " + r.game.questions.length + " remain. Write " + want + " new questions you are completely sure about (well-established facts only, exactly one clearly correct answer, nothing that changes over time). Keep every remaining question exactly as it is. For reference, the rejected ones were: " + bad.slice(0, 8).map(b => '"' + b.q + '" (' + (b.issue || "unverified") + ")").join("; ")]));
          }
        }
        return { raw: r, prep: { ok: false, errors: ["could not settle on enough verified questions"] } };
      }
      let cur = await settle(raw);
      for (let i = 0; !cur.prep.ok && i < 2; i++) {
        await step(2, "Tidying up the design");
        raw = track(await claude.repair(genre.id, game.prompt, cur.raw, cur.prep.errors));
        cur = await settle(raw);
      }
      if (!cur.prep.ok) throw new Error("spec invalid after repairs: " + cur.prep.errors.slice(0, 6).join("; "));
      let spec = cur.prep.spec, notes = cur.prep.notes;
      const artMemo = new Map(); let art = {}, artMeta = [];
      async function withArt(sp) {
        if (!(sp.customArt || []).length) { art = {}; artMeta = []; return; }
        const r = await prepareArt({ spec: sp, claude: { drawSvg: claude.drawSvg, drawModel: claude.drawModel, reviewAsset: claude.reviewAsset }, browser, db, log, memo: artMemo,
          onProgress: (d, n) => step(3, "Drawing custom art (" + d + " of " + n + ")") });
        art = r.art; artMeta = r.meta; usage.input_tokens += r.usage.input_tokens; usage.output_tokens += r.usage.output_tokens;
      }
      await step(3, (spec.customArt || []).length ? "Drawing custom art" : ""); await withArt(spec);

      // 3. assemble → playtest → review → repair
      for (let attempt = 1; attempt <= MAX_ATTEMPTS; attempt++) {
        await db.update("builds", "id=eq." + db.q(buildId), { attempts: attempt });
        await step(3, attempt > 1 ? "Rebuilding with fixes (try " + attempt + " of " + MAX_ATTEMPTS + ")" : "");
        const { html } = assemble(spec, { qa: true, art });
        await step(4, attempt > 1 ? "Playtesting again" : "");
        const qa = await genre.qa(browser, html, spec);
        log.info("build", buildId, genre.id, "attempt", attempt, "qa", qa.passed ? "passed" : qa.failures.length + " failures");
        let problems = qa.failures.slice(0, 12);
        if (qa.passed) {
          await step(5);
          const rev = track(await claude.review(game.prompt, spec, qa.screenshots));
          const min = Math.min.apply(null, Object.values(rev.scores));
          log.info("build", buildId, "review", JSON.stringify(rev.scores), rev.blocking_issues.length + " issues");
          if (!best || min > best.min) best = { spec, notes, qa, rev, min, attempt, art, artMeta };
          if (min >= PASS_SCORE && rev.blocking_issues.length === 0) break;
          problems = rev.blocking_issues.map(i => i.problem + " Fix: " + i.fix);
          Object.entries(rev.scores).forEach(([k, v]) => { if (v < PASS_SCORE) problems.push(k.replace("_", " ") + " scored " + v + "/10 and needs to be at least " + PASS_SCORE); });
        }
        if (attempt === MAX_ATTEMPTS) break;
        await step(qa.passed ? 5 : 4, "Fixing " + problems.length + " issue" + (problems.length === 1 ? "" : "s") + " found in " + (qa.passed ? "review" : "playtest"));
        const fixed = await settle(track(await claude.repair(genre.id, game.prompt, spec, problems)));
        if (fixed.prep.ok) { spec = fixed.prep.spec; notes = fixed.prep.notes; await withArt(spec); }
        else log.warn("repair produced invalid spec", fixed.prep.errors.slice(0, 4));
      }
      if (!best || best.min < SHIP_FLOOR) throw new UserFacingError("I couldn't get this game up to Sailor's quality bar. Try describing it a little differently, or tap rebuild.");

    }

    // 4. publish the final, non-QA build
    if (best.spec && best.spec.game && best.spec.game.files) await foundry.hydrate(best.spec.game.files.js).catch(e => log.warn("foundry hydrate", e.message));
    const { html } = assemble(best.spec, { qa: false, art: best.art, gameId: game.id });
    const version = (prev ? prev.version : 0) + 1;
    const path = game.owner_id + "/" + game.id + "/v" + version + "/index.html";
    await db.upload("game-builds", path, html, "text/html; charset=utf-8");
    const thumbnailPath = await saveThumbnail(db, best.qa, path, log);
    const report = { genre: genre.id, customArt: best.artMeta.map(m => ({ icon: m.icon, kind: m.kind, reused: m.fromLibrary, rounds: m.qa && m.qa.rounds, scores: m.qa && m.qa.scores })), checks: best.qa.checks, warnings: best.qa.warnings, scores: best.rev.scores, attempts: best.attempt, notes: best.notes, usage, seconds: Math.round((Date.now() - t0) / 1000) };
    await db.insert("game_versions", { game_id: game.id, owner_id: game.owner_id, version, manifest: { spec: best.spec, genre: genre.id, art: best.artMeta, modules: genre.modules.concat(COMMON_MODULES), engine: ENGINE_VERSION, runtime: "legacy-studio-web", studio_bundle: path }, bundle_path: path, qa_report: report });
    const slim = JSON.parse(JSON.stringify(best.spec)); if (genre.open) slim.game.files = { js: "(stored with the version)", css: "", html: "" };
    await db.update("games", "id=eq." + db.q(game.id), { title: best.spec.title, genre: genre.id, status: "ready", version, manifest: slim, thumbnail_path: thumbnailPath });
    let summary = genre.open && best.spec.summary ? best.spec.summary : best.rev.summary_for_user;
    if (best.spec.fit === "adapted" && best.spec.fit_note) summary = best.spec.fit_note + " " + summary;
    if ((best.remaining || []).length) summary += "\n\nIt plays and passed every test. What I'd still improve next: " + best.remaining.join(" ") + " Ask me and I'll keep going from this version.";
    await stopStatus();
    await db.update("messages", msg, { progress: 7, content: summary, state: "done" });
    await db.update("builds", "id=eq." + db.q(buildId), { status: "passed", finished_at: new Date().toISOString(), version, qa_report: report });
    log.info("build", buildId, "passed", genre.id, "v" + version, report.seconds + "s", JSON.stringify(usage));
    return { passed: true, version, genre: genre.id };
  } catch (e) {
    await stopStatus();
    // Another worker took this build over (stale lease): it owns every status write from here on.
    if (meter.leaseLost) { log.warn("build", buildId, "lease moved to another worker; leaving it untouched"); return { handedOff: true }; }
    if (e.code === "CREDITS" || e.code === "PROVIDER" || e.code === "REFERENCES" || e.code === "STOPPED" || e.code === "OUTPUT_LIMIT" || e.code === "STUCK" || e.code === "ROUNDS") {
      // Out of credits: save Claude's exact state so the build continues word for word after a top-up.
      const path = game.owner_id + "/" + game.id + "/checkpoints/" + buildId + ".json";
      const g = genre ? genre.id : null;
      if (e.checkpoint) await db.upload("game-builds", path, JSON.stringify({ genre: g, image_ids: build.image_ids || [], open: e.checkpoint }), "application/json");
      // Already paused by the owner's Stop (the screen updated instantly): only record where the checkpoint is.
      if (meter.ownerStopped) {
        if (e.checkpoint) await db.update("builds", "id=eq." + db.q(buildId) + "&status=eq.paused", { checkpoint_path: path }).catch(() => {});
        log.info("build", buildId, "stopped by owner");
        return { paused: true };
      }
      // This worker is shutting down (redeploy): put the build straight back in line for the next worker. The person
      // keeps seeing a running build; the next worker resumes from the checkpoint saved before this paid call.
      if (e.code === "STOPPED" && meter.handoff && !(await db.one("builds", "id=eq." + db.q(buildId)).catch(() => null) || {}).stop_requested) {
        const handed = await db.update("builds", "id=eq." + db.q(buildId) + "&status=eq.running&worker=eq." + db.q(build.worker), { status: "queued", started_at: null, heartbeat_at: null, ...(e.checkpoint ? { checkpoint_path: path } : {}) });
        if (!handed.length) return { handedOff: true };
        await db.update("messages", msg, { content: "Still working: picking up exactly where it left off", state: "running", progress }).catch(() => {});
        log.info("build", buildId, "handed off to the next worker");
        return { handedOff: true };
      }
      await db.update("builds", "id=eq." + db.q(buildId), { status: "paused", paused_at: new Date().toISOString(), ...(e.checkpoint ? { checkpoint_path: path } : {}), error: String(e.code + ": " + e.message).slice(0, 1000) });
      const why = e.code === "STOPPED" ? "Stopped. Everything Sailor made so far is saved. Tap Continue to carry on from exactly here."
        : e.code === "REFERENCES" ? "Your reference images are briefly unavailable. All progress is saved. Tap Continue to try loading them again."
        : e.code === "CREDITS" ? "You're out of credits. Top up and tap Continue, and I'll pick up exactly where I stopped."
        : e.code === "ROUNDS" ? "This one needs more work before it plays well. Everything Sailor made is saved. Tap Continue and it keeps going from exactly here."
        : e.code === "OUTPUT_LIMIT" || e.code === "STUCK" ? "Sailor paused this step so it doesn't spend more on answers it couldn't use. Everything it made is saved. Tap Continue and it picks up from exactly here."
        : "Sailor's game builder is briefly unavailable. Your progress is saved and you won't be charged twice. Tap Continue in a few minutes and I'll pick up exactly where I stopped.";
      await db.update("messages", msg, { content: why, state: "paused", progress }).catch(() => {});
      log[e.code === "CREDITS" ? "info" : "error"]("build", buildId, e.code === "CREDITS" ? "paused for credits" : "paused: Claude unavailable", e.code === "CREDITS" ? JSON.stringify(e.info || {}) : e.message);
      return { paused: true };
    }
    log.error("build", buildId, "failed", e.stack || e.message);
    const text = e.userFacing ? e.message : "Something went wrong while building. Tap rebuild to try again.";
    const hasPrev = await db.list("game_versions", "game_id=eq." + db.q(build.game_id) + "&select=version&limit=1").catch(() => []);
    await db.update("messages", msg, { content: text, state: "failed", progress }).catch(() => {});
    await db.update("games", "id=eq." + db.q(build.game_id), { status: hasPrev.length ? "ready" : "failed" }).catch(() => {});
    await db.update("builds", "id=eq." + db.q(buildId), { status: "failed", finished_at: new Date().toISOString(), error: String(e.message).slice(0, 1000) }).catch(() => {});
    return { passed: false, error: e.message };
  } finally { await stopStatus(); }
}

module.exports = { runBuild, ENGINE_VERSION, UserFacingError };
