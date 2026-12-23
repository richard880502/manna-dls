import type { WsLevel } from "../api/types";
import { printedItem, printedOption, keyVocabularyText, type SheetBlock } from "./worksheet";

/** One block of the editor as plain text, for 複製 (the title, instructions, steps, words and questions). */
export function editorBlockText(view: SheetBlock, level: WsLevel): string {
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
          meaning: v.definition,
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
