import { describe, expect, it } from "vitest";
import rules from "../../../api/tests/fixtures/worksheet_rules.json";
import type { Bloom, WsLevel } from "../api/types";
import { LEVEL_MAX, TOTAL_MAX, TOTAL_MIN } from "../lib/bloom";
import { MATERIAL_TEXT_MAX, MATERIAL_TITLE_MAX } from "../lib/materials";
import {
  ANSWER_FORMATS, MAX_REMOVED_SCAFFOLDS, TIERED_FORMATS, answerLines, columnsFromPrompt, isPlaceholderHeading, optionLabel, parseWordList,
  printedAnswer, printedOption, projectSheet, renumberRefs, shareCounts, usesChoices, withoutOwnNumber,
} from "../lib/worksheet";
import { worksheetContent, wsBlock, wsItem } from "../test/fixtures/worksheet";

describe("worksheet rules shared with Rust", () => {
  it("matches the shared answer labels and Bloom limits", () => {
    expect(ANSWER_FORMATS).toEqual(rules.answer_formats.all);
    expect(ANSWER_FORMATS.filter(usesChoices)).toEqual(rules.answer_formats.choices);
    expect(TIERED_FORMATS).toEqual(rules.answer_formats.tiered);
    expect({ total_min: TOTAL_MIN, total_max: TOTAL_MAX, level_max: LEVEL_MAX })
      .toEqual(rules.bloom_counts);
    expect({
      material_text_chars: MATERIAL_TEXT_MAX,
      material_title_chars: MATERIAL_TITLE_MAX,
      removed_scaffolds: MAX_REMOVED_SCAFFOLDS,
    }).toEqual(rules.limits);
  });

  it.each(rules.option_labels)("labels option $index as $expected", ({ index, expected }) => {
    expect(optionLabel(index)).toBe(expected);
  });

  it.each(rules.printed_options)("prints option $index with text $text", ({ text, index, expected }) => {
    expect(printedOption(text, index)).toBe(expected);
  });

  it.each(rules.printed_answers)("prints $answer for format $format", ({ format, answer, options, expected }) => {
    expect(printedAnswer(format, answer, options)).toBe(expected);
  });

  it.each(rules.columns)("reads table columns in $text", ({ text, expected }) => {
    expect(columnsFromPrompt(text)).toEqual(expected);
  });

  it.each(rules.placeholder_headings)("checks the heading '$text'", ({ text, expected }) => {
    expect(isPlaceholderHeading(text)).toBe(expected);
  });

  it.each(rules.answer_lines)("counts lines for $format in $level", ({ format, level, expected }) => {
    expect(answerLines({ answer_format: format }, level as WsLevel)).toBe(expected);
  });

  it.each(rules.question_numbers)("strips only a question number in '$text'", ({ text, expected }) => {
    expect(withoutOwnNumber(text)).toBe(expected);
  });

  it.each(rules.references)("renumbers references in $text", ({ text, numbers, expected }) => {
    const printed = new Map(Object.entries(numbers).map(([own, no]) => [Number(own), no!]));
    expect(renumberRefs(text, printed)).toBe(expected);
  });

  it.each(rules.word_lists)("reads a word list in $text", ({ text, expected }) => {
    expect(parseWordList(text)).toEqual(expected);
  });

  it.each(rules.share_counts)("counts what is shared in $prompt", ({ prompt, frame, expected }) => {
    const counts = shareCounts(prompt, frame);
    expect(counts && [counts.asked, counts.room]).toEqual(expected);
  });

  const lettered = worksheetContent(Array.from({ length: 60 }, (_, index) =>
    wsBlock(`b-${index}`, { instructions: "Read the passage." }),
  ));
  const letters = projectSheet(lettered, "standard", "student").blocks;
  it.each(rules.block_letters)("labels block $index as $expected", ({ index, expected }) => {
    expect(letters[index]?.label).toBe(expected);
  });

  const bloom = worksheetContent(rules.bloom_projection.blocks.map(({ id, bloom, instructions, item_levels }) =>
    wsBlock(id, {
      bloom: bloom as Bloom | null,
      instructions,
      items: item_levels.length
        ? [wsItem(`${id}-i1`, "What did you find?", { levels: item_levels as WsLevel[] })]
        : [],
    }),
  ));
  it.each(rules.bloom_projection.cases)("skips other Bloom blocks in $level", ({ level, expected }) => {
    const projected = projectSheet(bloom, level as WsLevel, "student");
    expect(projected.blocks.map(({ block, label, items }) => [block.id, label, items.map(({ no }) => no)]))
      .toEqual(expected);
  });
});
