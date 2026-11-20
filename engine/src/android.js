"use strict";
// Google Play packaging (phase 1): turns a published Sailor game into a signed Android App Bundle (.aab).
// The app is a Trusted Web Activity: full-screen Chrome showing the game's own address, verified by
// /.well-known/assetlinks.json. No AI, no paid APIs: icon art comes from the game's own QA screenshot.
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const crypto = require("crypto");

const PACKAGE_RE = /^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*){2,}$/;
const SHA_RE = /^([0-9A-F]{2}:){31}[0-9A-F]{2}$/;

/** Keystore password is derived, never stored: same secret + same game always gives the same key password. */
function keyPassword(secret, gameId) {
  if (!secret || secret.length < 24) throw new Error("ANDROID_KEY_SECRET must be set (24+ characters) on the engine");
  return crypto.createHmac("sha256", secret).update("sailor-android-upload:" + gameId).digest("base64url").slice(0, 32);
}

/** The TWA description bubblewrap turns into an Android project. Pure, so it is unit tested. */
function twaManifest(app, iconUrl) {
  if (!PACKAGE_RE.test(app.package_name)) throw new Error("Invalid Android package name");
  const start = new URL(app.start_url);
  if (start.protocol !== "https:") throw new Error("Android apps need an https game address");
  return {
    packageId: app.package_name,
    host: start.host,
    name: app.app_name,
    launcherName: app.app_name.slice(0, 12),
    display: "fullscreen",
    orientation: "default",
    themeColor: "#0F202C",
    navigationColor: "#0F202C",
    navigationColorDark: "#0F202C",
    navigationDividerColor: "#0F202C",
    navigationDividerColorDark: "#0F202C",
    backgroundColor: "#0F202C",
    enableNotifications: true,
    features: { playBilling: { enabled: true } },
    startUrl: start.pathname + start.search,
    iconUrl,
    maskableIconUrl: iconUrl,
    splashScreenFadeOutDuration: 300,
    signingKey: { path: "upload.jks", alias: "upload" },
    appVersionCode: app.version_code,
    appVersion: app.version_name,
    fallbackType: "customtabs",
    enableSiteSettingsShortcut: false,
    minSdkVersion: 21,
    generatorApp: "sailor",
  };
}

/** keytool -list -v output → "AA:BB:..." SHA-256. */
function parseSha256(text) {
  const m = /SHA-?256:\s*((?:[0-9A-F]{2}:){31}[0-9A-F]{2})/i.exec(text || "");
  return m ? m[1].toUpperCase() : null;
}

// Gradle shares the worker with Chromium and game builds; its default memory appetite gets it killed
// ("the daemon has disappeared"). Bounded heap, single worker, in-process Kotlin, no lingering daemon.
const GRADLE_PROPERTIES = [
  "org.gradle.jvmargs=-Xmx1024m -XX:MaxMetaspaceSize=512m -XX:+UseSerialGC -Dfile.encoding=UTF-8",
  "org.gradle.daemon=false",
  "org.gradle.parallel=false",
  "org.gradle.workers.max=1",
  "org.gradle.caching=false",
  "kotlin.compiler.execution.strategy=in-process",
  "kotlin.incremental=false",
  "android.useAndroidX=true",
  "",
].join("\n");

/** Gradle died from memory pressure or a killed process: worth one automatic retry. */
function isTransientGradleFailure(message) {
  return /daemon has disappeared|OutOfMemoryError|Java heap space|Metaspace|exit code 137|killed|Could not connect to the Gradle daemon|Gradle build daemon disappeared unexpectedly/i.test(String(message || ""));
}

/** Plain words for the creator; the raw error stays in the engine log. */
function friendlyAndroidError(message) {
  const m = String(message || "");
  if (isTransientGradleFailure(m)) return "Our app builder was too busy and stopped before finishing. Nothing was charged. Tap Try again.";
  if (/ANDROID_KEY_SECRET/.test(m)) return "Android packaging isn't switched on yet. Please contact Sailor's team.";
  if (/package name/i.test(m)) return "This game's address can't be used as an Android app name. Rename the game's address and try again.";
  if (/https game address/i.test(m)) return "This game needs a secure web address before it can become an Android app.";
  if (/storage|Upload failed/i.test(m)) return "We couldn't save the finished app file. Tap Try again.";
  if (/Could not download|timed out|ETIMEDOUT|ECONNRESET|network/i.test(m)) return "A download timed out while building your app. Tap Try again.";
  return "Something went wrong while building your Android app. Tap Try again.";
}

/** Square launcher art from the game's own screenshot (or its title), drawn by the browser we already run. */
async function renderIcon(browser, title, shotDataUrl) {
  const page = await browser.newPage({ viewport: { width: 512, height: 512 } });
  try {
    const letter = (String(title || "S").trim()[0] || "S").toUpperCase();
    const bg = shotDataUrl ? `background:#0F202C url(${shotDataUrl}) center/cover no-repeat;` : "background:radial-gradient(circle at 30% 25%,#2E7D9A,#0F202C 70%);";
    await page.setContent(`<html><body style="margin:0"><div style="width:512px;height:512px;${bg}display:flex;align-items:center;justify-content:center">${shotDataUrl ? "" : `<span style="font:800 300px system-ui,sans-serif;color:#F4EFE6">${letter.replace(/[<&>]/g, "")}</span>`}</div></body></html>`);
    return await page.screenshot({ type: "png" });
  } finally { await page.close().catch(() => {}); }
}

/** Serves one PNG on localhost so bubblewrap can "download" the icon. */
function serveOnce(png) {
  return new Promise(resolve => {
    const srv = http.createServer((req, res) => { res.writeHead(200, { "content-type": "image/png" }); res.end(png); });
    srv.listen(0, "127.0.0.1", () => resolve({ url: "http://127.0.0.1:" + srv.address().port + "/icon.png", close: () => srv.close() }));
  });
}

function storage(base, key) {
  const H = { apikey: key, Authorization: "Bearer " + key };
  const obj = (bucket, p) => base + "/storage/v1/object/" + bucket + "/" + p.split("/").map(encodeURIComponent).join("/");
  return {
    async ensureBucket(id) {
      const r = await fetch(base + "/storage/v1/bucket", { method: "POST", headers: Object.assign({ "content-type": "application/json" }, H), body: JSON.stringify({ id, name: id, public: false }) });
      if (!r.ok && r.status !== 409 && !/already exists/i.test(await r.text())) throw new Error("Could not prepare storage " + id);
    },
    async get(bucket, p) {
      const r = await fetch(obj(bucket, p), { headers: H });
      if(r.ok)return Buffer.from(await r.arrayBuffer());
      // Never replace a signing key just because Storage had an outage or denied a read.
      if(r.status===404)return null;
      throw new Error('Could not download existing '+bucket+' file ('+r.status+')');
    },
    async put(bucket, p, bytes, type) {
      const r = await fetch(obj(bucket, p), { method: "POST", headers: Object.assign({ "content-type": type, "x-upsert": "true" }, H), body: bytes });
      if (!r.ok) throw new Error("Upload failed (" + r.status + ")");
    },
  };
}

// If the creator saved their own Play Console key, send the bundle to their internal testing track.
// Upload problems never fail the bundle; the result is saved for the Android sheet.
async function sendToPlay(app, store, aab, log, upload = require("./play-upload.js").uploadToPlay) {
  const raw = await store.get("android-keys", app.game_id + "/play-key.json").catch(() => null);
  if (!raw) return null;
  const at = new Date().toISOString();
  let result;
  try {
    const r = await upload({ keyJson: raw.toString("utf8"), packageName: app.package_name, aab, track: "internal", releaseName: app.version_name });
    result = { ok: true, track: r.track, version_code: r.versionCode, version_name: app.version_name, at };
    log.info("play upload done", app.package_name, r.versionCode);
  } catch (e) {
    result = { ok: false, error: String((e && e.message) || e).slice(0, 300), version_name: app.version_name, at };
    log.warn("play upload failed", app.package_name, result.error);
  }
  await store.put("android-keys", app.game_id + "/play-status.json", Buffer.from(JSON.stringify(result)), "application/json").catch(() => {});
  return result;
}

async function packageAndroid(app, { db, browser, log = console, env = process.env, bubblewrap = require("@bubblewrap/core") }) {
  const store = storage(env.SUPABASE_URL.replace(/\/$/, ""), env.SUPABASE_SERVICE_ROLE_KEY);
  await store.ensureBucket("android-keys"); await store.ensureBucket("android-builds");
  const pass = keyPassword(env.ANDROID_KEY_SECRET, app.game_id);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "sailor-android-"));
  let icon = null;
  try {
    const { Config, JdkHelper, AndroidSdkTools, TwaGenerator, TwaManifest, GradleWrapper, KeyTool, JarSigner, ConsoleLog } = bubblewrap;
    const config = new Config(env.JAVA_HOME || "/usr/lib/jvm/java-17-openjdk-amd64", env.ANDROID_HOME || "/opt/android-sdk");
    const jdk = new JdkHelper(process, config);
    const sdk = await AndroidSdkTools.create(process, config, jdk, new ConsoleLog("android"));
    const keyFile = path.join(dir, "upload.jks"), keyOpts = { path: keyFile, alias: "upload", keypassword: pass, password: pass };
    const keytool = new KeyTool(jdk);

    // One upload key per game, forever: Google Play rejects updates signed with a different key.
    const saved = await store.get("android-keys", app.game_id + "/upload.jks");
    if (saved) fs.writeFileSync(keyFile, saved);
    else {
      await keytool.createSigningKey(Object.assign({ fullName: app.app_name, organizationalUnit: "Games", organization: "Sailor", country: "US" }, keyOpts));
      await store.put("android-keys", app.game_id + "/upload.jks", fs.readFileSync(keyFile), "application/octet-stream");
    }
    const sha = parseSha256(await keytool.list(keyOpts));
    if (!sha || !SHA_RE.test(sha)) throw new Error("Could not read the signing fingerprint");

    const game = await db.one("games", "id=eq." + db.q(app.game_id) + "&select=title,thumbnail_path");
    const shot = game && game.thumbnail_path ? await store.get("game-builds", game.thumbnail_path) : null;
    icon = await serveOnce(await renderIcon(browser, app.app_name, shot ? "data:image/png;base64," + shot.toString("base64") : null));

    const manifest = new TwaManifest(twaManifest(app, icon.url));
    await new TwaGenerator().createTwaProject(dir, manifest, new ConsoleLog("android"));
    fs.writeFileSync(path.join(dir, "gradle.properties"), GRADLE_PROPERTIES);
    const gradle = new GradleWrapper(process, sdk, dir);
    for (let attempt = 1; ; attempt++) {
      try { await gradle.executeGradleCommand(["bundleRelease", "--no-daemon", "--max-workers=1", "--stacktrace"]); break; }
      catch (e) {
        if (attempt >= 2 || !isTransientGradleFailure(e.message)) throw e;
        log.warn("android gradle stopped, retrying once", app.package_name, String(e.message).slice(0, 200));
        await new Promise(r => setTimeout(r, 5000));
      }
    }
    const unsigned = path.join(dir, "app/build/outputs/bundle/release/app-release.aab"), signed = path.join(dir, "app-release-signed.aab");
    await new JarSigner(jdk).sign({ path: keyFile, alias: "upload" }, pass, pass, unsigned, signed);

    const out = app.game_id + "/" + app.package_name + "-" + app.version_code + ".aab";
    await store.put("android-builds", out, fs.readFileSync(signed), "application/octet-stream");
    await db.update("android_apps", "game_id=eq." + db.q(app.game_id) + "&status=eq.building&worker=eq." + db.q(app.worker),
      { status: "ready", aab_path: out, upload_sha256: sha, error: null, finished_at: new Date().toISOString() });
    log.info("android bundle ready", app.package_name, app.version_code);
    await sendToPlay(app, store, fs.readFileSync(signed), log);
  } catch (e) {
    log.error("android packaging failed", app.package_name, e.message);
    await db.update("android_apps", "game_id=eq." + db.q(app.game_id) + "&status=eq.building&worker=eq." + db.q(app.worker),
      { status: "failed", error: friendlyAndroidError(e.message || e), finished_at: new Date().toISOString() }).catch(() => {});
  } finally {
    if (icon) icon.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

module.exports = { sendToPlay, keyPassword, twaManifest, parseSha256, packageAndroid, PACKAGE_RE, GRADLE_PROPERTIES, isTransientGradleFailure, friendlyAndroidError, storage };
