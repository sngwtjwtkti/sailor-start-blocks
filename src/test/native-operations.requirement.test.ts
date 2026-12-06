import { execFileSync } from "node:child_process";
import path from "node:path";
import { describe, expect, it } from "vitest";

// Native APIs use the real SQLite schema through Studio::memory(), never a mock DB.
// Only the external identity-verification boundary is replaced in the Rust tests.
function nativeCase(name: string) {
  const output = execFileSync("cargo", [
    "test", "--manifest-path", path.resolve("sailor-engine/operations/Cargo.toml"),
    "--test", "contracts", name, "--", "--exact", "--test-threads=1",
  ], { encoding: "utf8", timeout: 240_000, env: { ...process.env, CARGO_BUILD_JOBS: "2" } });
  expect(output).toContain("1 passed; 0 failed");
}

describe("Studio collaborators cannot touch store credentials", () => {
  it("An editor can edit games but cannot access store credentials or finance", () => {
    nativeCase("editors_cannot_manage_store_credentials_or_finance");
  }, 250_000);
  it("A playtester can test games but cannot edit or publish them", () => {
    nativeCase("playtesters_cannot_publish_or_edit");
  }, 250_000);
  it("A finance collaborator can read finances but cannot change store connections", () => {
    nativeCase("finance_is_read_only_and_has_no_store_credentials");
  }, 250_000);
  it("An outsider cannot access another studio's finances", () => {
    nativeCase("outsiders_cannot_read_another_workspace");
  }, 250_000);
});

describe("Only invited players can access closed builds before expiry", () => {
  it("An invited player's private session expires and cannot be used by someone else", () => {
    nativeCase("private_ring_sessions_are_account_bound_and_expire");
  }, 250_000);
  it("Visitors cannot discover private builds or publish them before their embargo ends", () => {
    nativeCase("private_builds_do_not_leak_into_public_discovery");
  }, 250_000);
  it("The owner can revoke access even after a player has redeemed an invite", () => {
    nativeCase("revoking_a_ring_blocks_existing_pack_sessions");
  }, 250_000);
});