"use strict";
// Sailor engine worker. Receives build requests from the start-build edge function, and also polls the
// database so no build is ever lost if a request doesn't arrive.
const http = require("http");
const crypto = require("crypto");
const { chromium } = require("playwright");
const { createDb } = require("./db.js");
const claude = require("./claude.js");
const { runBuild } = require("./pipeline.js");
const { isStale } = require("./recovery.js");
const { ENGINE_VERSION, sourceRelease } = require("./release.js");
const { packageAndroid } = require("./android.js");
const RELEASE = sourceRelease();
let ready = false, draining = false;

const PORT = Number(process.env.PORT || 8080);
const SECRET = process.env.WORKER_SECRET || "";
const CONCURRENCY = Number(process.env.SAILOR_CONCURRENCY || 2);
const MAX_REQUEUES = Number(process.env.SAILOR_MAX_REQUEUES || 5);
const DRAIN_MS = Number(process.env.SAILOR_DRAIN_SECONDS || 590) * 1000;
const WORKER_ID = (process.env.FLY_MACHINE_ID || process.env.RAILWAY_REPLICA_ID || require("os").hostname()).slice(0, 40);
const log = { info: (...a) => console.log(new Date().toISOString(), ...a), warn: (...a) => console.warn(new Date().toISOString(), ...a), error: (...a) => console.error(new Date().toISOString(), ...a) };

if (!SECRET || SECRET.length < 24) { log.error("WORKER_SECRET must be set (24+ characters)"); process.exit(1); }
if (!process.env.ANTHROPIC_API_KEY) { log.error("ANTHROPIC_API_KEY must be set"); process.exit(1); }
const db = createDb();

let browser = null;
async function getBrowser() {
  if (browser && browser.isConnected()) return browser;
  browser = await chromium.launch({ args: ["--no-sandbox", "--disable-dev-shm-usage", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] }); // software WebGL for the 3D asset renderer
  browser.on("disconnected", () => { browser = null; });
  return browser;
}
// Builds get a handle that relaunches Chromium when it crashed mid-build (out of memory in a playtest), retrying
// the open once, so a browser crash never fails a build whose paid code is already saved.
const isClosed = e => /has been closed|browser has disconnected|Target closed/i.test(String(e && e.message));
async function withBrowser(fn) {
  try { return await fn(await getBrowser()); }
  catch (e) { if (!isClosed(e)) throw e; if (browser) await browser.close().catch(() => {}); browser = null; log.warn("Chromium crashed; relaunching"); return fn(await getBrowser()); }
}
const liveBrowser = { newContext: o => withBrowser(b => b.newContext(o)), newPage: o => withBrowser(b => b.newPage(o)), isConnected: () => true };

const queue = [], active = new Set();
let androidBusy = false;
function enqueue(id) {
  if (!/^[0-9a-f-]{36}$/i.test(id) || active.has(id) || queue.includes(id)) return;
  queue.push(id); pump();
}
function pump() {
  while (ready && !draining && !androidBusy && active.size < CONCURRENCY && queue.length) {
    const id = queue.shift(); active.add(id);
    (async () => {
      try { await runBuild(id, { db, claude, browser: liveBrowser, workerId: WORKER_ID, log, draining: () => draining }); }
      catch (e) { log.error("unhandled build error", id, e.message); }
      finally { active.delete(id); pump(); }
    })();
  }
}

// Gradle gets an exclusive slot: Chromium game playtests must not compete for its memory.
async function pumpAndroid() {
  if (androidBusy || active.size || queue.length || draining || !ready) return;
  androidBusy = true;
  try {
    const job = (await db.rpc("claim_android_build", { _worker: WORKER_ID, _release: RELEASE }))[0];
    if (job) await packageAndroid(job, { db, browser: liveBrowser, log });
  } catch (e) { log.warn("android queue", e.message); }
  finally { androidBusy = false; pump(); }
}

async function poll() {
  try {
    ready = await db.rpc("register_engine_worker", { _worker: WORKER_ID, _release: RELEASE, _version: ENGINE_VERSION });
    if (!ready) { log.warn("Deployment blocked: engine source does not match approved release", RELEASE); return; }
    pump();
    const rows = await db.list("builds", "status=eq.queued&select=id&order=created_at.asc&limit=10");
    rows.forEach(r => enqueue(r.id));
    pumpAndroid();
    // Elapsed build duration is not a crash signal; only a silent heartbeat is. A worker that vanished (crash, kill)
    // has its build put back in line automatically: it resumes from the checkpoint saved before its last paid call,
    // so at most that one in-flight answer is lost. Bounded per build, then it pauses for the person.
    if (draining) return;
    const stuck = await db.list("builds", "status=eq.running&select=id,heartbeat_at,started_at,worker,requeues,checkpoint_path,message_id");
    for (const s of stuck) {
      if (active.has(s.id) || !isStale(s)) continue;
      const stamp = s.heartbeat_at ? "heartbeat_at=eq." + db.q(s.heartbeat_at) : "heartbeat_at=is.null&started_at=eq." + db.q(s.started_at);
      const where = "id=eq." + db.q(s.id) + "&status=eq.running&worker=eq." + db.q(s.worker) + "&" + stamp;
      if ((s.requeues || 0) < MAX_REQUEUES) {
        const moved = await db.update("builds", where, { status: "queued", started_at: null, heartbeat_at: null, requeues: (s.requeues || 0) + 1 });
        if (moved.length) { log.warn("build", s.id, "worker", s.worker, "went silent; resuming from its checkpoint (" + ((s.requeues || 0) + 1) + " of " + MAX_REQUEUES + ")"); enqueue(s.id); }
      } else await db.update("builds", where, { status: "paused", paused_at: new Date().toISOString(), error: "Worker disconnected repeatedly. Saved progress can be continued." });
    }
  } catch (e) { ready = false; log.warn("poll failed", e.message); }
}

function safeEqual(a, b) { const x = Buffer.from(a || ""), y = Buffer.from(b || ""); return x.length === y.length && crypto.timingSafeEqual(x, y); }

http.createServer((req, res) => {
  const send = (code, obj) => { res.writeHead(code, { "content-type": "application/json" }); res.end(JSON.stringify(obj)); };
  if (req.method === "GET" && req.url === "/health") return send(ready ? 200 : 503, { ok: ready, version: ENGINE_VERSION, release: RELEASE, worker: WORKER_ID, active: active.size, queued: queue.length });
  if (req.method === "POST" && req.url === "/build") {
    if (!safeEqual(req.headers["x-sailor-secret"], SECRET)) return send(401, { error: "unauthorized" });
    if (!ready) return send(503, { error: "Engine deployment is not approved", version: ENGINE_VERSION, release: RELEASE });
    let body = "";
    req.on("data", c => { body += c; if (body.length > 10000) req.destroy(); });
    req.on("end", () => { try { const { build_id } = JSON.parse(body || "{}"); enqueue(build_id); send(202, { queued: true }); } catch { send(400, { error: "bad request" }); } });
    return;
  }
  send(404, { error: "not found" });
}).listen(PORT, () => log.info("Sailor engine listening on", PORT, "as", WORKER_ID, "version", ENGINE_VERSION, "release", RELEASE));

setInterval(poll, 15000); poll();
// Redeploys send SIGTERM: stop taking work, let each active build stop before its next paid call and hand itself
// to the next worker (queued, resumed from its checkpoint), then exit. Railway's draining window covers this.
process.on("SIGTERM", async () => {
  if (draining) return; draining = true; ready = false;
  log.info("shutting down: handing", active.size, "build(s) to the next worker");
  queue.length = 0;
  const until = Date.now() + DRAIN_MS;
  while ((active.size || androidBusy) && Date.now() < until) await new Promise(r => setTimeout(r, 1000));
  if (browser) await browser.close().catch(() => {});
  process.exit(0);
});
