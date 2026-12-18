import { describe, expect, it } from "vitest";
import { revealLabel } from "./platform";

describe("revealLabel", () => {
  it("names the file manager on each system", () => {
    expect(revealLabel("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)")).toBe(
      "Show in Finder",
    );
    expect(revealLabel("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")).toBe(
      "Show in Explorer",
    );
    expect(revealLabel("Mozilla/5.0 (X11; Linux x86_64)")).toBe(
      "Show in folder",
    );
  });
});
