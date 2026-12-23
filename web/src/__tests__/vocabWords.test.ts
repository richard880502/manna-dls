// The words of a 單字學習單 (#642): the rules, and how ticking a suggestion edits the box.
import { describe, expect, it } from "vitest";
import { addWord, extrasValue, hasWord, parseWords, removeWord, wordsValue } from "../lib/vocab";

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

  it("takes 12 words and four-word phrases, and refuses a thirteenth", () => {
    const twelve = "abcdefghijkl".split("").map((c) => `word${c}`);
    expect(parseWords(twelve.join(",")).error).toBeNull();
    expect(parseWords([...twelve, "more"].join(",")).error).toBe("一份單字學習單最多 12 個字，請分成兩份。");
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
    expect(extrasValue([])).toBe("不加");
    expect(extrasValue(["concept_map", "synonyms"])).toBe("同反義、概念圖");
  });
});
