import { describe, expect, it } from "vitest";

import { printedHintLabel } from "../lib/worksheet/print";

describe("printedHintLabel", () => {
  it("adds the label when the hint has none of its own", () => {
    expect(printedHintLabel("read it")).toBe("Hint: ");
    expect(printedHintLabel("Start with the facts")).toBe("Hint: ");
  });

  it("skips the label when the hint already opens with one", () => {
    expect(printedHintLabel("Hint: read it")).toBe("");
    expect(printedHintLabel("hint: read it")).toBe("");
    expect(printedHintLabel("Start with: the facts")).toBe("");
    expect(printedHintLabel("Start with：the facts")).toBe("");
  });
});