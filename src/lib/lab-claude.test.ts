import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { makeSpec, extractJson, type SpecApi } from "./lab-claude.server";

const root: Record<string, unknown> = {};
new Function("window", "globalThis", readFileSync("public/lab/spec.js", "utf8"))(root, root);
const api = root["SailorSpec"] as SpecApi;
const good = JSON.stringify(api.fromPrompt("run as a penguin, 700m, 2 lives"));

describe("lab spec via Claude", () => {
  it("accepts a valid answer, even fenced", async () => { expect((await makeSpec("x idea", api, async () => "```json\n" + good + "\n```")).source).toBe("claude"); });
  it("retries once with the problems, then accepts", async () => { let n = 0; expect((await makeSpec("x idea", api, async () => (n++ ? good : '{"kit":"runner"}'))).source).toBe("claude"); });
  it("falls back to keywords when Claude stays invalid, fails or is off", async () => {
    for (const c of [async () => '{"kit":"runner"}', async () => "no", async () => { throw new Error("402"); }, null]) {
      const r = await makeSpec("run as a monkey", api, c); expect(r.source).toBe("keywords"); expect(api.validate(r.spec)).toEqual([]);
    }
  });
  it("extracts JSON from chatter", () => { expect(extractJson('sure {"a":1} ok')).toEqual({ a: 1 }); });
});
