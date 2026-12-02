import { describe, expect, it } from "vitest";
import { highlightRanges, matchesAll, MAX_TERMS, parseQuery } from "../lib/search";

const has = (raw: string, text: string) => matchesAll([text], raw);

describe("parseQuery", () => {
  it("splits at spaces and Chinese separators, lowercases, drops repeats", () => {
    expect(parseQuery(" 115　試題、AI,ai；參考答案 ")).toEqual([
      { word: false, text: "115" },
      { word: false, text: "試題" },
      { word: true, text: "ai" },
      { word: false, text: "參考答案" },
    ]);
    expect(parseQuery("  、 ")).toEqual([]);
    expect(parseQuery("a b c d e f g h i j")).toHaveLength(MAX_TERMS);
    expect(parseQuery("115學測 e-mail")).toEqual([
      { word: false, text: "115學測" },
      { word: true, text: "e-mail" },
    ]);
  });

  it("cuts the raw text at 200 characters", () => {
    expect(parseQuery(`${"a".repeat(200)} tail`)).toHaveLength(1);
  });
});

describe("matching", () => {
  it("an English word stands alone and may be plural", () => {
    expect(has("ai", "AI tools")).toBe(true);
    expect(has("ai", "AI-powered")).toBe(true);
    expect(has("ai", "AI科技")).toBe(true);
    expect(has("ai", "生成式ai")).toBe(true);
    expect(has("ai", "many AIs")).toBe(true);
    expect(has("ai", "daily railroad remain")).toBe(false);
    expect(has("ai", "aid")).toBe(false);
    expect(has("class", "two classes")).toBe(true);
    expect(has("class", "classroom")).toBe(false);
    expect(has("ai", "said: ai")).toBe(true);
  });

  it("other terms are substrings", () => {
    expect(has("115", "115學測英文_試題")).toBe(true);
    expect(has("課綱", "十二年國教課綱")).toBe(true);
    expect(has("課綱", "課程綱要")).toBe(false);
  });

  it("every term must occur somewhere, across texts", () => {
    expect(matchesAll(["115學測英文_試題"], "115 試題")).toBe(true);
    expect(matchesAll(["學測英文", "115、試題"], "115 試題")).toBe(true);
    expect(matchesAll(["115學測英文_答案"], "115 試題")).toBe(false);
    expect(matchesAll(["anything"], "")).toBe(true);
    expect(matchesAll([null, undefined], "x")).toBe(false);
  });
});

describe("highlightRanges", () => {
  it("marks every occurrence, plural suffix included, merged and sorted", () => {
    expect(highlightRanges("Many AIs and AI", "ai")).toEqual([
      { start: 5, end: 8 },
      { start: 13, end: 15 },
    ]);
    expect(highlightRanges("classroom classes", "class")).toEqual([{ start: 10, end: 17 }]);
    expect(highlightRanges("115學測英文_試題", "試題 115")).toEqual([
      { start: 0, end: 3 },
      { start: 8, end: 10 },
    ]);
    expect(highlightRanges("學測學測", "學測 測學")).toEqual([{ start: 0, end: 4 }]);
    expect(highlightRanges("abc", "")).toEqual([]);
  });
});
