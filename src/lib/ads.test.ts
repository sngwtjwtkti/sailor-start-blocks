import { describe, expect, it } from "vitest";
import { normalizePublisher, maskPublisher, widenCsp, SAILOR_CREATOR_SHARE } from "./ads";

describe("ads", () => {
  it("accepts Google publisher IDs only", () => {
    expect(normalizePublisher("pub-1234567890123456")).toBe("ca-pub-1234567890123456");
    expect(normalizePublisher("ca-pub-12")).toBeNull();
    expect(normalizePublisher("<script>")).toBeNull();
  });
  it("masks the stored ID", () => {
    expect(maskPublisher("ca-pub-1234567890123456")).toBe("ca-pub-••••3456");
  });
  it("creators keep 70% of Sailor Ads", () => {
    expect(SAILOR_CREATOR_SHARE).toBe(0.7);
  });
  it("opens the game CSP only for Google ads", () => {
    const html = '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; script-src \'unsafe-inline\'; frame-src \'none\'">';
    const out = widenCsp(html);
    expect(out).toContain("script-src 'unsafe-inline' https://pagead2.googlesyndication.com");
    expect(out).not.toContain("frame-src 'none'");
  });
});
