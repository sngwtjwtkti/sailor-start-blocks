import { execFileSync } from "node:child_process";
import path from "node:path";
import { describe, expect, it } from "vitest";

describe("Native Modal GPU integration", () => {
  it("keeps private transport, rights checks, checksums, and no-retry behavior intact", () => {
    const output = execFileSync("python3", ["-m", "unittest", "test_modal_worker", "-v"], {
      cwd: path.resolve("sailor-engine/tools/trellis2"),
      encoding: "utf8",
      timeout: 30_000,
      stdio: "pipe",
    });
    expect(output).toBe("");
  });
});