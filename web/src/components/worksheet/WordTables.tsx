import { useEffect, useRef } from "react";
import type { WsBlock, WsVocab } from "../../api/types";
import { BLOCK_KIND_LABEL, POS_OPTIONS, type SheetBlock } from "../../lib/worksheet";
import { SheetText } from "./SheetText";
import { KeyVocabulary } from "./KeyVocabulary";
import type { WorksheetController } from "./useWorksheet";
import { blockPatch } from "./blockPatch";

/** The rows one block's 字詞表 may have (the server keeps at most this many). */
const MAX_VOCAB_ROWS = 60;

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
  locked,
}: {
  ws: WorksheetController;
  block: WsBlock;
  name: string;
  locked: boolean;
}) {
  const root = useRef<HTMLDivElement>(null);
  /** The row just added (its index in block.vocabulary): its Word field takes the focus once it is on the page. */
  const pending = useRef<number | null>(null);
  const count = block.vocabulary.length;
  useEffect(() => {
    const i = pending.current;
    if (i === null) return;
    pending.current = null;
    root.current?.querySelector<HTMLElement>(`.ws-vocab-word-${i}`)?.focus();
  }, [count]);

  if (block.vocabulary.length === 0) return null;
  // The table's language is the worksheet's (one switch, next to 字詞表放在學習單最後).
  const zh = ws.state?.content.vocabulary_language === "zh";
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
            className="text-link is-plain"
            disabled={locked || full}
            aria-label={`新增單字（${title}）`}
            onClick={() => {
              pending.current = block.vocabulary.length;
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
                onChange={(word) =>
                  patch((b) => ({
                    ...b,
                    vocabulary: b.vocabulary.map((x, j) => (j === i ? { ...x, word, level: null } : x)),
                  }))
                }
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
              <SheetText
                label={zh ? `${rowName} 的中文解釋` : `${rowName} 的解釋`}
                value={zh ? (v.meaning_zh ?? "") : v.definition}
                placeholder={zh ? `還沒有中文字義，先印英文：${v.definition}` : undefined}
                lang={zh ? "zh-Hant" : "en"}
                disabled={locked}
                onChange={(text) =>
                  patch((b) => ({
                    ...b,
                    vocabulary: b.vocabulary.map((x, j) =>
                      j === i ? (zh ? { ...x, meaning_zh: text } : { ...x, definition: text }) : x,
                    ),
                  }))
                }
              />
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
                onClick={() =>
                  patch((b) =>
                    b.vocabulary.length === 1
                      ? { ...b, vocabulary: [], vocabulary_removed: b.vocabulary }
                      : { ...b, vocabulary: b.vocabulary.filter((_, j) => j !== i) },
                  )
                }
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
  locked,
}: {
  ws: WorksheetController;
  views: SheetBlock[];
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
          locked={locked}
        />
      ))}
    </section>
  );
}
