import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { WsBlock, WsLevel, WsScaffold } from "../../api/types";
import { MAX_REMOVED_SCAFFOLDS, SCAFFOLD_TYPE_LABEL, STEPS_LEAD } from "../../lib/worksheet";
import { SheetText } from "./SheetText";
import { WordFamilyCard } from "./WordFamilyCard";
import { WordBankEditor } from "./WordBankEditor";
import type { WorksheetController } from "./useWorksheet";
import type { BlockPatch } from "./blockPatch";
import { LevelChips } from "./LevelChips";
import { PrintedAs } from "./PrintedAs";

/** 刪除 keeps the scaffold apart so 恢復 can put it back as it was. */
const removeScaffold = (b: WsBlock, s: WsScaffold): WsBlock => ({
  ...b,
  scaffolds: b.scaffolds.filter((x) => x.id !== s.id),
  scaffolds_removed: [...(b.scaffolds_removed ?? []), s].slice(-MAX_REMOVED_SCAFFOLDS),
});

/** The words the scaffold's own heading had. */
const scaffoldLabel = (s: WsScaffold) =>
  s.type === "procedural" ? SCAFFOLD_TYPE_LABEL.procedural : `${SCAFFOLD_TYPE_LABEL[s.type]}：${s.kind}`;

export function ScaffoldEditor({
  scaffold: s, ws, name, levels, locked, edits: { patch, patchScaffold }, printedAs,
}: {
  scaffold: WsScaffold;
  ws: WorksheetController;
  name: string;
  levels: WsLevel[];
  locked: boolean;
  edits: BlockPatch;
  printedAs: (text: string) => string | null;
}) {
  if (s.type === "procedural") {
    return (
      <div data-scaffold={s.id} className="ws-procedure" role="group" tabIndex={-1} aria-label={`程序鷹架 ${name}`}>
        <p className="ws-support-head" lang="zh-Hant">
          <span className={s.auto ? "ws-auto" : ""}>
            {SCAFFOLD_TYPE_LABEL.procedural}
            {s.auto ? "（自動產生）" : ""}
          </span>
          <LevelChips
            name="這個鷹架"
            all={levels}
            value={s.levels}
            disabled={locked}
            onChange={(next) => patchScaffold(s.id, (x) => ({ ...x, levels: next }))}
          />
          <button
            type="button"
            className="text-link is-plain"
            disabled={locked}
            aria-label="刪除程序鷹架"
            onClick={() => patch((b) => removeScaffold(b, s))}
          >
            刪除
          </button>
        </p>
        {!s.heading?.trim() && <p className="ws-steps-lead">{STEPS_LEAD}</p>}
        <ol>
          {s.steps.map((stepText, i) => (
            // oxlint-disable-next-line react/no-array-index-key -- plain strings, edited in place
            <li key={i}>
              <SheetText
                label={`步驟 ${i + 1}（${name}）`}
                value={stepText}
                disabled={locked}
                onChange={(text) =>
                  patchScaffold(s.id, (x) => ({ ...x, steps: x.steps.map((v, j) => (j === i ? text : v)) }))
                }
              />
              <PrintedAs text={printedAs(stepText)} />
              {s.review?.includes(stepText) && (
                <p className="ws-step-review" role="note">
                  請老師確認：這一步用到的細節，這一區的題目裡沒有。
                </p>
              )}
            </li>
          ))}
        </ol>
      </div>
    );
  }
  return (
  <div data-scaffold={s.id} className="ws-support" role="group" tabIndex={-1} aria-label={`鷹架 ${s.kind}`}>
    <p className="ws-support-head" lang="zh-Hant">
      <span>
        {SCAFFOLD_TYPE_LABEL[s.type]}：{s.kind}
      </span>
      <LevelChips
        name="這個鷹架"
        all={levels}
        value={s.levels}
        disabled={locked}
        onChange={(next) => patchScaffold(s.id, (x) => ({ ...x, levels: next }))}
      />
      <button
        type="button"
        className="text-link is-plain"
        disabled={locked}
        aria-label={`刪除鷹架 ${s.kind}`}
        onClick={() => patch((b) => removeScaffold(b, s))}
      >
        刪除
      </button>
    </p>
    {s.heading === "Word family" && s.content.startsWith("Word: ") ? (
      <WordFamilyCard content={s.content} disabled={locked} onChange={(content) => patchScaffold(s.id, x => ({...x,content}))} />
    ) : s.bank ? (
      <WordBankEditor ws={ws} scaffold={s} bank={s.bank} name={name} locked={locked} onChange={(change) => patchScaffold(s.id, change)} />
    ) : (
      <SheetText
        label={`${s.kind}（${name}）`}
        value={s.content}
        disabled={locked}
        onChange={(text) => patchScaffold(s.id, (x) => ({ ...x, content: text }))}
      />
    )}
  </div>
  );
}

/** 恢復: the scaffolds deleted from this block, one line each, put back as they were. */
export function RestoreScaffolds({ block, name, locked, edits }: { block: WsBlock; name: string; locked: boolean; edits: BlockPatch }) {
  const removed = block.scaffolds_removed ?? [];
  /** The block section these lines sit in: scaffold ids repeat across blocks, so the lookup stays inside it. */
  const root = useRef<HTMLElement | null>(null);
  // Counted, so restoring the same scaffold a second time moves the focus again.
  const [restored, setRestored] = useState<{ id: string; n: number } | null>(null);
  // The keyboard keeps its place: focus moves to the group the scaffold lands back in.
  useEffect(() => {
    if (!restored || !root.current) return;
    const key = typeof CSS !== "undefined" && CSS.escape ? CSS.escape(restored.id) : restored.id;
    root.current.querySelector<HTMLElement>(`[data-scaffold="${key}"]`)?.focus();
  }, [restored]);
  // 刪除 takes the scaffold's own button away, so the focus falls to <body> and a screen reader says
  // nothing about the new 「…已刪除 恢復」 line: move it to that line's 恢復 button. Only for an id that
  // was not shown before, and only while the focus is nowhere — a sheet opened with removed
  // scaffolds, or an undo, must not steal it. No setState: the line is already in the DOM here.
  const shown = useRef(new Set(removed.map((s) => s.id)));
  useLayoutEffect(() => {
    const fresh = removed.filter((s) => !shown.current.has(s.id));
    shown.current = new Set(removed.map((s) => s.id));
    const last = fresh.at(-1);
    if (!last) return;
    const active = document.activeElement;
    if (active && active !== document.body) return;
    const id = last.id;
    const key = typeof CSS !== "undefined" && CSS.escape ? CSS.escape(id) : id;
    root.current?.querySelector<HTMLElement>(`[data-restore-scaffold="${key}"]`)?.focus();
  });
  if (removed.length === 0) return null;
  const { patch } = edits;
  return (
    <>
      {removed.map((s) => (
        <p
          key={s.id}
          ref={(el) => {
            if (el) root.current = el.closest("section");
          }}
          className="ws-support-head ws-vocab-restore"
          lang="zh-Hant"
        >
          <span>{scaffoldLabel(s)}已刪除</span>
          <button
            type="button"
            className="text-link is-plain"
            disabled={locked}
            data-restore-scaffold={s.id}
            aria-label={`恢復${scaffoldLabel(s)}（${name}）`}
            onClick={(e) => {
              root.current = e.currentTarget.closest("section");
              setRestored((r) => ({ id: s.id, n: (r?.n ?? 0) + 1 }));
              patch((b) => {
                const left = (b.scaffolds_removed ?? []).filter((x) => x.id !== s.id);
                const next: WsBlock = { ...b, scaffolds: [...b.scaffolds, s] };
                if (left.length === 0) delete next.scaffolds_removed;
                else next.scaffolds_removed = left;
                return next;
              });
            }}
          >
            恢復
          </button>
        </p>
      ))}
    </>
  );
}
