import { describe, expect, it } from "vitest";
import { promptPlaceholder } from "../components/worksheet/ItemAnswer";

describe("promptPlaceholder (issue #543)", () => {
  it("every format gets a Chinese placeholder that never starts with an English letter", () => {
    const formats: Array<string | null> = [
      "填空題",
      "選擇題",
      "是非題",
      "配對題",
      "簡答題",
      "表格整理",
      "圖像組織",
      "段落寫作",
      null,
    ];
    for (const format of formats) {
      const placeholder = promptPlaceholder(format);
      expect(placeholder).toMatch(/[一-鿿]/);
      expect(/^[A-Za-z]/.test(placeholder)).toBe(false);
    }
  });
});
