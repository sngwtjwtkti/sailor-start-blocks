"use strict";
// Sailor engine worker. Receives build requests from the start-build edge function, and also polls the
// database so no build is ever lost if a request doesn't arrive.
const http = require("http");
const crypto = require("crypto");
const { chromium } = require("playwright");
const { createDb } = require("./db.js");
const claude = require("./claude.js");
const { runBuild } = require("./pipeline.js");

const PORT = Number(process.env.PORT || 8080);
const SECRET = process.env.WORKER_SECRET || "";
const CONCURRENCY = Number(process.env.SAILOR_CONCURRENCY || 2);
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

const queue = [], active = new Set();
function enqueue(id) {
  if (!/^[0-9a-f-]{36}$/i.test(id) || active.has(id) || queue.includes(id)) return;
  queue.push(id); pump();
}
function pump() {
  while (active.size < CONCURRENCY && queue.length) {
    const id = queue.shift(); active.add(id);
    (async () => {
      try { await runBuild(id, { db, claude, browser: await getBrowser(), workerId: WORKER_ID, log }); }
      catch (e) { log.error("unhandled build error", id, e.message); }
      finally { active.delete(id); pump(); }
    })();
  }
}

async function poll() {
  try {
    const rows = await db.list("builds", "status=eq.queued&select=id&order=created_at.asc&limit=10");
    rows.forEach(r => enqueue(r.id));
    // Builds stuck in "running" (worker crashed mid-build) go back to the queue once, then fail.
    const cutoff = new Date(Date.now() - 15 * 60 * 1000).toISOString();
    const stuck = await db.list("builds", "status=eq.running&started_at=lt." + cutoff + "&select=id,requeues");
    for (const s of stuck) {
      if ((s.requeues || 0) < 1) await db.update("builds", "id=eq." + s.id, { status: "queued", requeues: (s.requeues || 0) + 1 });
      else await db.update("builds", "id=eq." + s.id, { status: "failed", error: "timed out", finished_at: new Date().toISOString() });
    }
  } catch (e) { log.warn("poll failed", e.message); }
}

function safeEqual(a, b) { const x = Buffer.from(a || ""), y = Buffer.from(b || ""); return x.length === y.length && crypto.timingSafeEqual(x, y); }

http.createServer((req, res) => {
  const send = (code, obj) => { res.writeHead(code, { "content-type": "application/json" }); res.end(JSON.stringify(obj)); };
  if (req.method === "GET" && req.url === "/health") return send(200, { ok: true, active: active.size, queued: queue.length });
  if (req.method === "POST" && req.url === "/build") {
    if (!safeEqual(req.headers["x-sailor-secret"], SECRET)) return send(401, { error: "unauthorized" });
    let body = "";
    req.on("data", c => { body += c; if (body.length > 10000) req.destroy(); });
    req.on("end", () => { try { const { build_id } = JSON.parse(body || "{}"); enqueue(build_id); send(202, { queued: true }); } catch { send(400, { error: "bad request" }); } });
    return;
  }
  send(404, { error: "not found" });
}).listen(PORT, () => log.info("Sailor engine listening on", PORT, "as", WORKER_ID));

setInterval(poll, 15000); poll();
process.on("SIGTERM", async () => { log.info("shutting down"); if (browser) await browser.close().catch(() => {}); process.exit(0); });
