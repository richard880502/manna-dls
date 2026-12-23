// 句型學習單 (#642): the rules of the inputs, and what the editor's preview does with 自己找規則.
import { describe, expect, it } from "vitest";
import {
  EXAMPLE_TOO_LONG,
  PATTERN_NOT_ENGLISH,
  PATTERN_REQUIRED,
  PATTERN_TOO_LONG,
  RULE_INCOMPLETE,
  RULE_TOO_LONG,
  TOO_MANY_EXAMPLES,
  cleanPattern,
  isDiscover,
  parseExamples,
  patternError,
  ruleError,
} from "../lib/pattern";
import { emptySettings, projectSheet } from "../lib/worksheet";
import { wsBlock, worksheetContent } from "../test/fixtures/worksheet";

describe("the pattern", () => {
  it("is 1 to 120 characters with a Latin letter", () => {
    expect(patternError("  so +   adj. + that ")).toBeNull();
    expect(cleanPattern("  so +   adj. + that ")).toBe("so + adj. + that");
    expect(patternError("   ")).toBe(PATTERN_REQUIRED);
    expect(patternError("假設語氣")).toBe(PATTERN_NOT_ENGLISH);
    expect(patternError("a".repeat(120))).toBeNull();
    expect(patternError("a".repeat(121))).toBe(PATTERN_TOO_LONG);
  });

  it("takes textbook sentences one to a line, at most 8 of 200 characters", () => {
    expect(parseExamples(" One. \n\nTwo.\n")).toEqual({ examples: ["One.", "Two."], error: null });
    expect(parseExamples("a\n".repeat(8)).error).toBeNull();
    expect(parseExamples("a\n".repeat(9)).error).toBe(TOO_MANY_EXAMPLES);
    expect(parseExamples("a".repeat(200)).error).toBeNull();
    expect(parseExamples("a".repeat(201)).error).toBe(EXAMPLE_TOO_LONG);
  });

  it("needs all three fields of the rule, each at most 200 characters", () => {
    const rule = { form: "so + adj.", meaning: "very", function: "to stress" };
    expect(ruleError(rule)).toBeNull();
    expect(ruleError({ ...rule, meaning: "  " })).toBe(RULE_INCOMPLETE);
    expect(ruleError({ ...rule, function: "a".repeat(201) })).toBe(RULE_TOO_LONG);
  });
});

describe("the preview of a 自己找規則 sheet", () => {
  const ask = { pattern: "so … that", examples: [], form: "f", meaning: "m", function: "u" };
  const sheet = (approach: "discover" | "rule_first") =>
    worksheetContent(
      [
        wsBlock("r", { pattern_step: "rule", instructions: "The Rule" }),
        wsBlock("p", { pattern_step: "practice", instructions: "Practice" }),
      ],
      {
        show_objectives: approach === "rule_first",
        objectives: [{ id: "o1", text: "t", student_facing_en: "I can use it.", origin: "ai" }] as never,
        chosen: { settings: { ...emptySettings(), pattern: { ...ask, approach } }, auto: [], item_budget: 0, reasons: [] },
      },
    );
  const level = "standard" as const;

  it("gives the rule page no letter and keeps the objectives to the teacher", () => {
    const content = sheet("discover");
    expect(isDiscover(content)).toBe(true);
    expect(projectSheet(content, level, "student").blocks.map((b) => b.label)).toEqual(["", "A"]);
    expect(projectSheet(content, level, "student").objectives).toEqual([]);
    expect(projectSheet(content, level, "teacher").objectives).not.toEqual([]);
  });

  it("is an ordinary block when the rule comes first", () => {
    const content = sheet("rule_first");
    expect(isDiscover(content)).toBe(false);
    expect(projectSheet(content, level, "student").blocks.map((b) => b.label)).toEqual(["A", "B"]);
    expect(projectSheet(content, level, "student").objectives).not.toEqual([]);
  });
});
