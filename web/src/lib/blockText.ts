import type { WsLevel, WsVocabLang } from "../api/types";
import { printedItem, printedOption, keyVocabularyText, pickMeaning, type SheetBlock } from "./worksheet";

/**
 * One block of the editor as plain text, for 複製 (the title, instructions, steps, words and
 * questions); `lang`: the language this version prints its Key Vocabulary meanings in.
 */
export function editorBlockText(view: SheetBlock, level: WsLevel, lang: WsVocabLang = "en"): string {
  const { block } = view;
  const lines: string[] = [`${view.label ? `${view.label}. ` : ""}${block.title}`];
  if (block.instructions.trim()) lines.push(block.instructions);
  view.scaffolds.forEach((s) => {
    if (s.type === "procedural") {
      s.steps.forEach((step, i) => lines.push(`${i + 1}. ${step}`));
    } else {
      lines.push(`${s.kind}: ${s.content}`);
    }
  });
  // A row the teacher has not written a word in yet is not a word: print and export skip it too.
  lines.push(
    ...keyVocabularyText(
      block.vocabulary
        .filter((v) => v.word.trim() !== "")
        .map((v, i) => ({
          id: `${v.word}-${i}`,
          word: v.word,
          pos: v.pos ?? "",
          task: v.task_word === true,
          // A 單字學習單 in English has no Chinese in place of a missing meaning (the server's rule).
          meaning: block.word_step && lang === "en" ? v.definition : pickMeaning(v.definition, v.meaning_zh, lang),
        })),
    ),
  );
  view.items.forEach(({ item, no }) => {
    const { prompt, options, hint, start, frame, share } = printedItem(item, level);
    lines.push(`${no}. ${prompt}`);
    options.forEach((o, i) => lines.push(`   ${printedOption(o, i)}`));
    if (hint) lines.push(`   Hint: ${hint}`);
    if (start) lines.push(`   Start: ${start}`);
    if (frame) lines.push(`   Sentence frame: ${frame}`);
    if (share) lines.push(`   Share: ${share}`);
  });
  return lines.filter((l) => l.trim() !== "").join("\n");
}
