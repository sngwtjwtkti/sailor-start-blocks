"use strict";
// Talks to the native engine's tool server (`engine-core --tools <dir>`): one JSON object per line each way.
const { spawn } = require("child_process");
const readline = require("readline");

class ToolHost {
  constructor(bin, dir, { timeoutMs = 120000 } = {}) {
    this.timeoutMs = timeoutMs; this.queue = []; this.closed = false;
    const env = { ...process.env }; // lavapipe path is inherited when the worker image sets it
    this.proc = spawn(bin, ["--tools", dir], { stdio: ["pipe", "pipe", "pipe"], env });
    this.proc.on("error", e => this._fail(e));
    this.proc.on("exit", () => { this.closed = true; this._fail(new Error("engine tool server exited")); });
    this.proc.stderr.on("data", () => {});
    readline.createInterface({ input: this.proc.stdout }).on("line", line => {
      const w = this.queue.shift(); if (!w) return;
      clearTimeout(w.timer);
      try { w.resolve(JSON.parse(line)); } catch (e) { w.reject(new Error("engine answered with invalid JSON")); }
    });
  }
  _fail(e) { while (this.queue.length) { const w = this.queue.shift(); clearTimeout(w.timer); w.reject(e); } }
  call(tool, args = {}) {
    if (this.closed) return Promise.reject(new Error("engine tool server is closed"));
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { reject(new Error("engine tool timed out: " + tool)); this.close(); }, this.timeoutMs);
      this.queue.push({ resolve, reject, timer });
      this.proc.stdin.write(JSON.stringify({ tool, args }) + "\n");
    });
  }
  close() { this.closed = true; try { this.proc.stdin.end(); this.proc.kill(); } catch (_) {} }
}
module.exports = { ToolHost };
