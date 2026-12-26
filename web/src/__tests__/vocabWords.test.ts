// The words of a 單字學習單 (#642): the rules, and how ticking a suggestion edits the box.
import { describe, expect, it } from "vitest";
import { addWord, hasWord, onlyWordQuestions, parseWords, readExtras, removeWord, wordsValue } from "../lib/vocab";

describe("parseWords", () => {
  it("takes one a line or comma separated, in order, without repeats of any case", () => {
    expect(parseWords("Waste, recycle\n  give up ，WASTE、don’t\n\n")).toEqual({
      words: ["Waste", "recycle", "give up", "don't"],
      error: null,
    });
    expect(parseWords("  \n , ")).toEqual({ words: [], error: null });
    expect(parseWords("well-known")).toEqual({ words: ["well-known"], error: null });
  });

  it.each(["浪費", "waste2", "a; b", "one two three four five", "'", "give - up", "a".repeat(41)])("refuses %s", (bad) => {
    expect(parseWords(`apple\n${bad}`).error).toBe(`「${bad}」不是英文單字或片語。`);
  });

  it("takes 13 and 60 words and four-word phrases, and refuses a sixty-first", () => {
    const sixty = Array.from({ length: 60 }, (_, i) => `w${String.fromCharCode(97 + Math.floor(i / 26), 97 + (i % 26))}`);
    expect(parseWords(sixty.slice(0, 13).join(",")).error).toBeNull();
    expect(parseWords(sixty.join(",")).error).toBeNull();
    expect(parseWords([...sixty, "more"].join(",")).error).toBe(
      "一份最多 60 個字：每個字都要由 AI 寫題目，再多會做不完。請分成兩份。",
    );
    expect(parseWords("as a matter of").error).toBeNull();
    expect(parseWords("a".repeat(40)).error).toBeNull();
  });
});

describe("ticking", () => {
  it("adds on a line of its own and keeps what was typed", () => {
    expect(addWord("", "waste")).toBe("waste");
    expect(addWord("apple, banana", "waste")).toBe("apple, banana\nwaste");
    expect(addWord("apple\n", "waste")).toBe("apple\nwaste");
    expect(addWord("apple,", "waste")).toBe("apple,waste");
    expect(addWord("Waste\napple", "waste")).toBe("Waste\napple");
  });

  it("removes only that word", () => {
    expect(removeWord("apple, Waste, pear", "waste")).toBe("apple, pear");
    expect(removeWord("waste\napple", "waste")).toBe("apple");
    expect(removeWord("apple\nwaste", "waste")).toBe("apple");
    expect(removeWord("waste", "waste")).toBe("");
    expect(removeWord("wasteful, waste, 浪費", "waste")).toBe("wasteful, 浪費");
    expect(removeWord("waste\nwaste", "waste")).toBe("");
    expect(hasWord("apple, Waste", "waste")).toBe(true);
    expect(hasWord("wasteful", "waste")).toBe(false);
  });
});

describe("rows", () => {
  it("names the first four words and how many in all", () => {
    expect(wordsValue(["a", "b"])).toBe("a、b");
    expect(wordsValue(["a", "b", "c", "d", "e", "f"])).toBe("a、b、c、d 等 6 個字");
  });

  it("reads 加選活動 kept before the mind map had its own id", () => {
    expect(readExtras(["concept_map", "synonyms", "nonsense"])).toEqual(["synonyms", "mind_map"]);
    expect(readExtras(["relation_map", "mind_map"])).toEqual(["mind_map", "relation_map"]);
  });

  it("knows a section with vocabulary questions only", () => {
    for (const label of ["詞彙題（第 1–10 題）", "字彙題（第 1、3 題）", "詞彙題（第 1–5 題）、字彙題（第 6–10 題）"])
      expect(onlyWordQuestions(label)).toBe(true);
    for (const label of ["閱讀測驗（第 31–34 題）", "詞彙題（第 1–10 題）、綜合測驗（第 11–20 題）", "", null, undefined])
      expect(onlyWordQuestions(label)).toBe(false);
  });
});
