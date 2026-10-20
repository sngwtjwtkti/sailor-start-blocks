"use strict";
const assert = require("assert");
const { keyPassword, twaManifest, parseSha256 } = require("../src/android.js");
const S = "x".repeat(32);
// Same game always gets the same key password (updates must be signed by the same key); games differ.
assert.strictEqual(keyPassword(S, "g1"), keyPassword(S, "g1"));
assert.notStrictEqual(keyPassword(S, "g1"), keyPassword(S, "g2"));
assert.throws(() => keyPassword("short", "g1"));
const app = { package_name: "games.sailor.spider_man", app_name: "Spider-Man Open World", start_url: "https://spider-man.sailor.games/", version_code: 3, version_name: "1.0.3" };
const m = twaManifest(app, "http://127.0.0.1:1/icon.png");
assert.strictEqual(m.host, "spider-man.sailor.games");
assert.strictEqual(m.appVersionCode, 3);
assert.strictEqual(m.display, "fullscreen");
assert.ok(m.launcherName.length <= 12);
assert.throws(() => twaManifest(Object.assign({}, app, { package_name: "Bad Name" }), "x"));
assert.throws(() => twaManifest(Object.assign({}, app, { start_url: "http://x.sailor.games/" }), "x"));
const fp = Array.from({ length: 32 }, () => "AB").join(":");
assert.strictEqual(parseSha256("Certificate fingerprints:\n\t SHA1: 00\n\t SHA256: " + fp.toLowerCase()), fp);
assert.strictEqual(parseSha256("nothing"), null);
// Gradle killed for memory gets one automatic retry and a plain-language message, never a stack trace.
const { GRADLE_PROPERTIES, isTransientGradleFailure, friendlyAndroidError } = require("../src/android.js");
const daemonGone = "Command failed: ./gradlew bundleRelease --stacktrace\nThe message received from the daemon indicates that the daemon has disappeared.";
assert.ok(isTransientGradleFailure(daemonGone));
assert.ok(!isTransientGradleFailure("Invalid Android package name"));
assert.ok(!/gradlew|daemon|stacktrace/i.test(friendlyAndroidError(daemonGone)));
assert.ok(/Try again/.test(friendlyAndroidError(daemonGone)));
assert.ok(/-Xmx1024m/.test(GRADLE_PROPERTIES) && /org\.gradle\.daemon=false/.test(GRADLE_PROPERTIES));
console.log("android packaging: ok");
// A failed keystore read must never create a new signing key for an existing app.
(async()=>{
  const {storage}=require('../src/android');const original=global.fetch;
  try{
    global.fetch=async()=>new Response('outage',{status:503});
    await assert.rejects(storage('https://example.invalid','test-only').get('android-keys','game/upload.jks'),/Could not download existing/);
    global.fetch=async()=>new Response('missing',{status:404});
    assert.equal(await storage('https://example.invalid','test-only').get('android-keys','game/upload.jks'),null);
    global.fetch=async()=>new Response(Buffer.from('existing-upload-key'));
    assert.equal((await storage('https://example.invalid','test-only').get('android-keys','game/upload.jks')).toString(),'existing-upload-key');
  }finally{global.fetch=original;}
  console.log('Android key reads fail closed on outages');
})().catch(e=>{console.error(e);process.exitCode=1});
