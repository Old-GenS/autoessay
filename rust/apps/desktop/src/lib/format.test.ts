import { describe, expect, it } from "vitest";
import { fmtElapsed, fmtScore, fmtTokens } from "./format";

describe("format", () => {
  it("formats scores", () => {
    expect(fmtScore(8.25)).toBe("8.3");
    expect(fmtScore(null)).toBe("–");
  });
  it("formats token counts", () => {
    expect(fmtTokens(950)).toBe("950");
    expect(fmtTokens(12_400)).toBe("12.4k");
    expect(fmtTokens(2_500_000)).toBe("2.50M");
  });
  it("formats elapsed time", () => {
    expect(fmtElapsed(42_000)).toBe("42 s");
    expect(fmtElapsed(125_000)).toBe("2 min 05 s");
  });
});
