import { describe, expect, it } from "vitest";
import { assetLinks } from "./assetlinks";

describe("assetLinks", () => {
  it("lists the app's package and every fingerprint so Android opens the game full screen", () => {
    const s = assetLinks({ package_name: "games.sailor.spider_man", fingerprints: ["AA", "BB"] })[0]!;
    expect(s.target.package_name).toBe("games.sailor.spider_man");
    expect(s.target.sha256_cert_fingerprints).toEqual(["AA", "BB"]);
    expect(s.relation).toEqual(["delegate_permission/common.handle_all_urls"]);
  });
  it("returns an empty statement when the game has no ready Android app", () => {
    expect(assetLinks(null)).toEqual([]);
    expect(assetLinks({ package_name: "a.b.c", fingerprints: [] })).toEqual([]);
  });
});
