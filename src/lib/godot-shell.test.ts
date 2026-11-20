import { describe, it, expect } from "vitest";
import { godotShell, parseManifest, versionOf } from "./godot-shell";
const m = { kind: "godot", v: 1, title: 'Frog <Pond>', engine: "0123456789abcdef", pck: "o/g/v4/index.pck", sizes: { pck: 10, wasm: 20 } } as const;
describe("Godot player shell", () => {
  it("loads the shared engine and the game's own version pack", () => {
    const h = godotShell("g1", "o/g/v4/godot.json", m);
    expect(h).toContain('src="/gx/engine/0123456789abcdef/index.js"');
    expect(h).toContain('"mainPack":"/gx/g1/4.pck"');
    expect(h).toContain("'wasm-unsafe-eval'");
    expect(h).toContain("Frog &lt;Pond&gt;");
  });
  it("rejects manifests that aren't Godot or have a bad engine id", () => {
    expect(parseManifest(JSON.stringify(m))).not.toBeNull();
    expect(parseManifest(JSON.stringify({ ...m, engine: "../x" }))).toBeNull();
    expect(parseManifest("<html>")).toBeNull();
  });
  it("reads the version from the bundle path", () => expect(versionOf("o/g/v12/godot.json")).toBe("12"));
});
