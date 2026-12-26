import { useEffect, useRef } from "react";
import type { WsBlock, WsLevel, WsVocab } from "../../api/types";
import { BLOCK_KIND_LABEL, POS_OPTIONS, vocabLanguage, type SheetBlock } from "../../lib/worksheet";
import { SheetText } from "./SheetText";
import { KeyVocabulary } from "./KeyVocabulary";
import type { WorksheetController } from "./useWorksheet";
import { blockPatch } from "./blockPatch";

/** The rows one block's 字詞表 may have (the server keeps at most this many). */
const MAX_VOCAB_ROWS = 60;

/** The server refuses a longer word. */
const MAX_WORD_CHARS = 80;

/** A word is one line: a line break (with the spaces around it) becomes one space, and the rest is cut. */
const cleanWord = (text: string): string => text.replace(/\s*\n\s*/g, " ").slice(0, MAX_WORD_CHARS);

/**
 * Where the focus goes after row `i` is deleted: the Word field of the row that takes its place in
 * the same group, else the Word field of the row before it in that group, else that group's
 * 「新增單字」. The rows are keyed by index, so without this the focus stays on the 刪除 button of
 * the row that moved up.
 */
const focusAfterDelete = (rows: WsVocab[], i: number): string => {
  const academic = rows[i]?.task_word === true;
  const group: number[] = [];
  rows.forEach((v, j) => {
    if ((v.task_word === true) === academic) group.push(j);
  });
  const p = group.indexOf(i);
  // The rows are keyed by index: only the ones after `i` move down one index; the ones before `i`
  // keep theirs.
  const next = group[p + 1];
  if (next !== undefined) return `.ws-vocab-word-${next - 1}`;
  const before = group[p - 1];
  return before !== undefined ? `.ws-vocab-word-${before}` : `.ws-vocab-add-${academic ? "academic" : "content"}`;
};

/** A row the teacher adds: nothing is known about it yet; the server looks the word up on save. */
const newVocabRow = (task: boolean): WsVocab => ({
  word: "",
  level: null,
  definition: "",
  context: "",
  paragraph_id: null,
  pos: "",
  ...(task ? { task_word: true } : {}),
});

/** One block's 字詞表: in its block, or (字詞表放在學習單最後) after the last block. */
export function WordTable({
  ws,
  block,
  name,
  level,
  locked,
}: {
  ws: WorksheetController;
  block: WsBlock;
  name: string;
  /** The version shown: its meanings can be in a language of their own. */
  level: WsLevel;
  locked: boolean;
}) {
  const root = useRef<HTMLDivElement>(null);
  /** What takes the focus once the rows are drawn again: the Word field of a row, or a group's 「新增單字」. */
  const pending = useRef<string | null>(null);
  const count = block.vocabulary.length;
  useEffect(() => {
    const selector = pending.current;
    if (selector === null) return;
    pending.current = null;
    root.current?.querySelector<HTMLElement>(selector)?.focus();
  }, [count]);

  if (block.vocabulary.length === 0) return null;
  // What this version prints (顯示): one meaning to edit, or both.
  const lang = ws.state ? vocabLanguage(ws.state.content, level) : "en";
  const { patch } = blockPatch(ws, block.id);
  const full = block.vocabulary.length >= MAX_VOCAB_ROWS;
  return (
    <div ref={root}>
      <p className="ws-support-head" lang="zh-Hant">
        <span>字詞表</span>
        <button
          type="button"
          className="text-link is-plain"
          disabled={locked}
          aria-label={`刪除字詞表 ${name}`}
          // The rows are kept apart so 恢復字詞表 can bring them back.
          onClick={() => patch((b) => ({ ...b, vocabulary: [], vocabulary_removed: b.vocabulary }))}
        >
          刪除
        </button>
      </p>
      <KeyVocabulary
        label={`字詞表 ${name}`}
        extraHead={<span lang="zh-Hant">級別</span>}
        actionsHead={<span className="sr-only">操作</span>}
        groupFooter={(title) => (
          <button
            type="button"
            className={`text-link is-plain ws-vocab-add-${title.toLowerCase()}`}
            disabled={locked || full}
            aria-label={`新增單字（${title}）`}
            onClick={() => {
              pending.current = `.ws-vocab-word-${block.vocabulary.length}`;
              patch((b) => ({ ...b, vocabulary: [...b.vocabulary, newVocabRow(title === "Academic")] }));
            }}
          >
            新增單字
          </button>
        )}
        rows={block.vocabulary.map((v, i) => {
          // A row the teacher has not written a word in yet is called 「新的單字」.
          const rowName = v.word.trim() || "新的單字";
          return {
            id: String(i),
            task: v.task_word === true,
            word: (
              <SheetText
                label={`單字 ${rowName}`}
                value={v.word}
                placeholder="輸入單字"
                lang="en"
                className={`ws-vocab-word-${i}`}
                disabled={locked}
                // Only the word changes: the old level is not this word's, the rest stays.
                onChange={(text) => {
                  const word = cleanWord(text);
                  patch((b) => ({
                    ...b,
                    vocabulary: b.vocabulary.map((x, j) => (j === i ? { ...x, word, level: null } : x)),
                  }));
                }}
              />
            ),
            pos: (
              <select
                className="ws-pos"
                aria-label={`${rowName} 的詞性`}
                value={v.pos ?? ""}
                disabled={locked}
                onChange={(e) =>
                  patch((b) => ({
                    ...b,
                    vocabulary: b.vocabulary.map((x, j) => (j === i ? { ...x, pos: e.target.value } : x)),
                  }))
                }
              >
                <option value="">（未填）</option>
                {POS_OPTIONS.map((p) => (
                  <option key={p} value={p}>
                    {p}
                  </option>
                ))}
              </select>
            ),
            meaning: (
              <>
                {lang !== "zh" && (
                  <SheetText
                    label={`${rowName} 的解釋`}
                    value={v.definition}
                    disabled={locked}
                    onChange={(text) =>
                      patch((b) => ({
                        ...b,
                        vocabulary: b.vocabulary.map((x, j) => (j === i ? { ...x, definition: text } : x)),
                      }))
                    }
                  />
                )}
                {lang !== "en" && (
                  <SheetText
                    label={`${rowName} 的中文解釋`}
                    value={v.meaning_zh ?? ""}
                    placeholder={lang === "zh" ? `還沒有中文字義，先印英文：${v.definition}` : "還沒有中文字義，先只印英文"}
                    lang="zh-Hant"
                    disabled={locked}
                    onChange={(text) =>
                      patch((b) => ({
                        ...b,
                        vocabulary: b.vocabulary.map((x, j) => (j === i ? { ...x, meaning_zh: text } : x)),
                      }))
                    }
                  />
                )}
              </>
            ),
            extra: (
              <span lang="zh-Hant" className="ws-vocab-level">
                {v.word.trim() === ""
                  ? ""
                  : v.task_word
                    ? "指示用語"
                    : v.level === null
                      ? "級別未知"
                      : `第 ${v.level} 級`}
              </span>
            ),
            actions: (
              <button
                type="button"
                className="text-link is-plain"
                disabled={locked}
                aria-label={`刪除單字 ${rowName}`}
                // Deleting the last row keeps them apart, so 恢復字詞表 can bring them back.
                onClick={() => {
                  if (block.vocabulary.length === 1) {
                    patch((b) => ({ ...b, vocabulary: [], vocabulary_removed: b.vocabulary }));
                    return;
                  }
                  // The rows are keyed by index: the focus moves to the row that took this one's place.
                  pending.current = focusAfterDelete(block.vocabulary, i);
                  patch((b) => ({ ...b, vocabulary: b.vocabulary.filter((_, j) => j !== i) }));
                }}
              >
                刪除
              </button>
            ),
          };
        })}
      />
    </div>
  );
}

/** 恢復字詞表: a block whose table was deleted keeps its rows; the server puts them back. */
export function RestoreWordTable({
  ws,
  block,
  name,
  locked,
}: {
  ws: WorksheetController;
  block: WsBlock;
  name: string;
  locked: boolean;
}) {
  if (block.vocabulary.length > 0 || (block.vocabulary_removed ?? []).length === 0) return null;
  return (
    <p className="ws-support-head ws-vocab-restore" lang="zh-Hant">
      <span>字詞表已刪除</span>
      <button
        type="button"
        className="text-link is-plain is-gold"
        disabled={locked}
        aria-label={`恢復字詞表 ${name}`}
        onClick={() => void ws.restoreWordTable(block.id)}
      >
        恢復字詞表
      </button>
    </p>
  );
}

/** 字詞表放在學習單最後: the blocks' tables, edited here, printed after the last block. */
export function EndWordTables({
  ws,
  views,
  level,
  locked,
}: {
  ws: WorksheetController;
  views: SheetBlock[];
  level: WsLevel;
  locked: boolean;
}) {
  const withWords = views.filter((v) => v.block.vocabulary.length > 0);
  if (withWords.length === 0) return null;
  return (
    <section className="ws-block ws-vocab-end" aria-label="字詞表（學習單最後）">
      <h3 lang="zh-Hant">字詞表</h3>
      {withWords.map((v) => (
        <WordTable
          key={v.block.id}
          ws={ws}
          block={v.block}
          name={v.label || BLOCK_KIND_LABEL[v.block.kind]}
          level={level}
          locked={locked}
        />
      ))}
    </section>
  );
}
