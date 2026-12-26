import { NoteCard } from "../notes/NoteCard";
import { NoteDraftForm, type NoteDraftValue } from "../notes/NoteDraftForm";
import { useEffect, useId, useRef, useState } from "react";
import type {
  CreateWorksheetCommentRequest,
  WorksheetComment,
  WsBlock,
  WsItem,
  WsProposal,
  WsProposalChange,
  WsProposalExtraChange,
} from "../../api/types";
import {
  COMMENT_STATUS_LABEL,
  INSTRUCTION_MAX,
  NOTE_PLACEHOLDER,
  REVISE_PLACEHOLDER,
  openAiNotes,
  placeOf,
  type NumberOf,
  type SheetSelection,
} from "../../lib/blockRevise";
import { clipQuote } from "../../lib/materials";
import { printedAnswer, printedOption } from "../../lib/worksheet";
import { ErrorText, MannaWorking } from "../common";
import { QueueLine } from "../RunProgress";
import { PictureOutcomeList, PrepImageThumbs } from "../prep/ImageAttach";
import { Icon } from "../Icon";
import type { BlockRevise } from "./useBlockRevise";

export { useBlockRevise, type BlockRevise, type BlockReviseOptions } from "./useBlockRevise";

// ---------------------------------------------------------------- one note

function WorksheetNoteCard({ note, place, ctl }: { note: WorksheetComment; place: string; ctl: BlockRevise }) {
  const open = note.status === "open";
  return (
    <NoteCard
      className={`anno-note ws-note${open ? "" : " is-done"}${note.anchor.status === "lost" ? " is-lost" : ""}`}
      label={`我的註記：${place}`}
      heading={
        <>
          <span>{place}</span>
          {note.quote && <span className="anno-quote" lang="en">「{clipQuote(note.quote)}」</span>}
          <span className={`anno-flag${open ? "" : " is-quiet"}`}>{COMMENT_STATUS_LABEL[note.status]}</span>
        </>
      }
      note={note.note}
      rows={2}
      busy={ctl.busy}
      shared={note.share_with_ai}
      question="刪除這則註記？學習單不會變動。"
      onSave={(text) => ctl.updateNote(note, { note: text })}
      onShare={(share_with_ai) => void ctl.updateNote(note, { share_with_ai })}
      onDelete={() => ctl.deleteNote(note)}
      focusAfterDelete={(card) =>
        card?.closest(".ws-block")?.querySelector(".ws-block-head") ?? document.getElementById("main-content")
      }
      afterEditActions={
        <button
          type="button"
          className="text-link is-plain"
          disabled={ctl.busy}
          onClick={() => void ctl.updateNote(note, { status: open ? "dismissed" : "open" })}
        >
          {open ? "略過" : "改回待處理"}
        </button>
      }
    />
  );
}

function NoteDraft({
  draft,
  place,
  ctl,
  onDone,
}: {
  draft: SheetSelection;
  place: string;
  ctl: BlockRevise;
  onDone: () => void;
}) {
  function save({ note, shared }: NoteDraftValue, revise: boolean) {
    const body: CreateWorksheetCommentRequest = {
      block_id: draft.block_id,
      field: draft.field,
      ...(draft.item_id ? { item_id: draft.item_id } : {}),
      ...(draft.start !== undefined && draft.end !== undefined ? { start: draft.start, end: draft.end } : {}),
      ...(draft.quote ? { quote: draft.quote } : {}),
      note,
      share_with_ai: shared,
    };
    void ctl.addNote(body, revise).then((ok) => ok && onDone());
  }

  return (
    <NoteDraftForm
      heading={
        <>
          <span>{place}</span>
          {draft.quote && <span className="anno-quote" lang="en">「{clipQuote(draft.quote)}」</span>}
        </>
      }
      rows={2}
      placeholder={NOTE_PLACEHOLDER}
      busy={ctl.busy}
      revising={ctl.running}
      onSave={(data) => save(data, false)}
      onSaveAndRevise={(data) => save(data, true)}
      onCancel={onDone}
    />
  );
}

/** 「改這一區」 in the editor: one sentence for this block. */
export function ReviseForm({
  name,
  blockId,
  ctl,
  onDone,
}: {
  name: string;
  blockId: string;
  ctl: BlockRevise;
  onDone: () => void;
}) {
  const ids = useId();
  const [text, setText] = useState("");
  const ref = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    ref.current?.focus();
  }, []);
  return (
    <form
      className="ws-revise-form"
      aria-label={`請 Manna 改${name}`}
      lang="zh-Hant"
      onSubmit={(e) => {
        e.preventDefault();
        const instruction = text.trim();
        if (!instruction) return;
        void ctl.revise(blockId, { instruction }).then((ok) => ok && onDone());
      }}
    >
      <label htmlFor={`${ids}-text`}>想怎麼改{name}？</label>
      <textarea
        id={`${ids}-text`}
        ref={ref}
        rows={2}
        maxLength={INSTRUCTION_MAX}
        value={text}
        placeholder={REVISE_PLACEHOLDER}
        onChange={(e) => setText(e.target.value)}
      />
      <div className="anno-actions">
        <button
          type="submit"
          className="primary-button small-button"
          disabled={ctl.busy || ctl.running || text.trim() === ""}
        >
          請 Manna 改這一區
        </button>
        <button type="button" className="text-link is-plain" onClick={onDone}>
          取消
        </button>
      </div>
    </form>
  );
}

// ---------------------------------------------------------------- the proposal

const CHANGE_LABEL: Record<WsProposalChange["change"], string> = {
  kept: "不變",
  modified: "修改",
  new: "新增",
  removed: "刪除",
};

function ItemLines({ item, teacher }: { item: WsItem; teacher: boolean }) {
  return (
    <>
      {item.options.length > 0 && (
        <ul className="prep-sheet-options" lang="en">
          {item.options.map((o, i) => (
            <li key={o}>{printedOption(o, i)}</li>
          ))}
        </ul>
      )}
      {item.frame?.trim() && (
        <p className="ws-proposal-answer">
          句型框架：
          <span className="ws-frame-print" lang="en">
            {item.frame}
          </span>
        </p>
      )}
      {teacher && item.answer.trim() && (
        <p className="ws-proposal-answer">
          參考答案：<span lang="en">{printedAnswer(item.answer_format, item.answer, item.options)}</span>
        </p>
      )}
    </>
  );
}

const EXTRA_GROUP_LABEL: Record<WsProposalExtraChange["group"], string> = {
  scaffold: "鷹架",
  word: "字詞表",
  gloss: "Glossary",
};

/** What a scaffold, a row of the word table or a Glossary entry says, in one line. */
function extraText(block: WsBlock, c: WsProposalExtraChange): string | null {
  if (c.group === "scaffold") {
    const s = block.scaffolds.find((x) => x.id === c.id);
    if (!s) return null;
    return s.type === "procedural" ? s.steps.map((step, i) => `${i + 1}. ${step}`).join("　") : s.content;
  }
  if (c.group === "word") {
    const v = block.vocabulary.find((x) => x.word.trim().toLowerCase() === c.id);
    return v ? v.definition : null;
  }
  const g = (block.glosses ?? []).find((x) => x.word.trim().toLowerCase() === c.id);
  return g ? g.meaning_zh : null;
}

/** The scaffolds, the word table and the Glossary that Manna would change, add or remove. */
function ExtraChanges({ changes, before, after }: { changes: WsProposalExtraChange[]; before: WsBlock; after: WsBlock }) {
  if (changes.length === 0) return null;
  return (
    <ul className="ws-proposal-items ws-proposal-extras" aria-label="鷹架與字詞表的修改">
      {changes.map((c) => {
        const text = extraText(c.change === "removed" ? before : after, c);
        const old = c.change === "modified" ? extraText(before, c) : null;
        return (
          <li key={`${c.group}-${c.id}-${c.change}`} className={`is-${c.change}`}>
            <span className="anno-flag is-quiet">{CHANGE_LABEL[c.change]}</span>{" "}
            <span lang="zh-Hant">
              {EXTRA_GROUP_LABEL[c.group]}（{c.label}）
            </span>
            {text !== null && (
              <>
                {"："}
                {c.change === "removed" ? <del lang="en">{text}</del> : <span lang="en">{text}</span>}
              </>
            )}
            {old !== null && old !== text && (
              <p className="ws-proposal-old">
                原本：<del lang="en">{old}</del>
              </p>
            )}
          </li>
        );
      })}
    </ul>
  );
}

/** Manna's proposal for one block: what changed, and 採用／放棄／再改一次. */
export function ProposalPanel({
  proposal,
  ctl,
  teacher = true,
}: {
  proposal: WsProposal;
  ctl: BlockRevise;
  /** Show the reference answers (the teacher version, the editor). */
  teacher?: boolean;
}) {
  const p = proposal;
  // The attempts of this round (the ones 再改一次 set aside, then the newest); the newest shows first.
  const attempts = [...(p.earlier ?? []), p];
  const [view, setView] = useState<{ latest: number; at: number } | null>(null);
  const at = view && view.latest === p.id ? Math.min(view.at, attempts.length - 1) : attempts.length - 1;
  const shown = attempts[at] ?? p;
  if (p.status === "running" && p.queue) {
    return (
      <div className="ws-proposal-running" lang="zh-Hant">
        <QueueLine queue={p.queue} onCancelled={ctl.reload} />
      </div>
    );
  }
  if (p.status === "running") {
    return (
      <MannaWorking className="manna-label prep-working ws-proposal-running" lang="zh-Hant">
        Manna 正在改這一區…
      </MannaWorking>
    );
  }
  if (p.status === "failed" || p.status === "stale") {
    return (
      <div className="ws-proposal is-failed" role="alert" lang="zh-Hant">
        {p.origin === "compose_adapt" && <p className="field-hint">配合新課文調整</p>}
        <p>{p.error || "這次沒有改成。"}</p>
        <div className="anno-actions">
          <button
            type="button"
            className="secondary-button small-button"
            disabled={ctl.busy || ctl.running}
            onClick={() => void ctl.retry(p)}
          >
            再改一次
          </button>
          <button type="button" className="text-link is-plain" disabled={ctl.busy} onClick={() => void ctl.reject(p)}>
            知道了
          </button>
        </div>
      </div>
    );
  }
  if (p.status !== "proposed") return null;
  const s = shown;
  const pictureActions = s.picture_actions ?? [];
  // Only pictures to add, redraw or remove: there is no changed block, but 採用 still does it.
  if ((!s.block || !s.changes) && pictureActions.length === 0) return null;
  const after = s.block ?? s.before;
  const changes = s.changes ?? { title: false, instructions: false, items: [], extras: [] };
  const find = (block: WsBlock, id: string) => block.items.find((i) => i.id === id);
  const go = (to: number) => setView({ latest: p.id, at: to });
  return (
    <section className="ws-proposal" aria-label="Manna 的修改建議" lang="zh-Hant">
      <p className="manna-label ws-proposal-head">
        <span className="star" aria-hidden="true" />
        Manna 的修改建議{p.origin === "compose_adapt" ? "（配合新課文調整）" : ""}{attempts.length === 1 && p.round > 1 ? `（第 ${p.round} 次）` : ""}：還沒有改進學習單，按「採用」才會寫入。
      </p>
      {attempts.length > 1 && (
        <div className="ws-proposal-attempts" role="group" aria-label="這一區的各次建議">
          <button
            type="button"
            className="text-link is-plain"
            aria-label="上一次的建議"
            disabled={ctl.busy || at === 0}
            onClick={() => go(at - 1)}
          >
            <Icon name="collapse" className="is-glyph" />
          </button>
          <span role="status" aria-live="polite" aria-atomic="true">
            第 {at + 1} 次（共 {attempts.length} 次）
          </span>
          <button
            type="button"
            className="text-link is-plain"
            aria-label="下一次的建議"
            disabled={ctl.busy || at === attempts.length - 1}
            onClick={() => go(at + 1)}
          >
            <Icon name="next" className="is-glyph" />
          </button>
        </div>
      )}
      {attempts.length > 1 && s.instruction && s.origin !== "compose_adapt" && <p className="ws-proposal-asked">這次的要求：{s.instruction}</p>}
      {s.reply && <p className="ws-proposal-reply">{s.reply}</p>}
      {changes.title && (
        <p className="ws-proposal-field">
          標題：<ins lang="en">{after.title}</ins> <del lang="en">{s.before.title}</del>
        </p>
      )}
      {changes.instructions && (
        <p className="ws-proposal-field">
          作答指示：<ins lang="en">{after.instructions}</ins> <del lang="en">{s.before.instructions}</del>
        </p>
      )}
      <PrepImageThumbs images={s.images} />
      <ol className="ws-proposal-items" aria-label="修改後的題目">
        {changes.items.map((c) => {
          const item = c.change === "removed" ? find(s.before, c.id) : find(after, c.id);
          if (!item) return null;
          const old = c.change === "modified" ? find(s.before, c.id) : undefined;
          return (
            <li key={`${c.change}-${c.id}`} className={`is-${c.change}`}>
              <span className="anno-flag is-quiet">{CHANGE_LABEL[c.change]}</span>{" "}
              {c.change === "removed" ? (
                <del lang="en">{item.prompt}</del>
              ) : (
                <span lang="en" className={c.change === "kept" ? "ws-proposal-kept" : undefined}>
                  {item.prompt}
                </span>
              )}
              {old && old.prompt !== item.prompt && (
                <p className="ws-proposal-old">
                  原本：<del lang="en">{old.prompt}</del>
                </p>
              )}
              {c.change !== "kept" && c.change !== "removed" && <ItemLines item={item} teacher={teacher} />}
            </li>
          );
        })}
      </ol>
      <ExtraChanges changes={changes.extras} before={s.before} after={after} />
      {pictureActions.length > 0 && (
        <div className="ws-proposal-pictures" role="group" aria-label="圖片">
          <h4>圖片</h4>
          <ul>
            {pictureActions.map((a, i) => (
              <li key={`${a.slot_id}-${i}`} data-action={a.action}>
                {a.text}
              </li>
            ))}
          </ul>
          <p className="field-hint">按「採用」後才會畫圖或移除圖片。</p>
        </div>
      )}
      <div className="anno-actions">
        <button
          type="button"
          className="primary-button small-button"
          aria-disabled={ctl.busy || undefined}
          onClick={() => {
            if (!ctl.busy) void ctl.accept(s);
          }}
        >
          採用
        </button>
        <button
          type="button"
          className="secondary-button small-button"
          aria-disabled={ctl.busy || undefined}
          onClick={() => {
            if (!ctl.busy) void ctl.reject(p);
          }}
        >
          放棄
        </button>
        <button
          type="button"
          className="text-link is-plain"
          aria-disabled={ctl.busy || undefined}
          onClick={() => {
            if (!ctl.busy) void ctl.retry(s);
          }}
        >
          再改一次
        </button>
      </div>
    </section>
  );
}

// ---------------------------------------------------------------- right after 採用

/** 「已採用 Manna 的修改。」 with 復原: shown until the block is changed again by anything. */
function AcceptedNotice({ blockId, ctl }: { blockId: string; ctl: BlockRevise }) {
  const ref = useRef<HTMLDivElement>(null);
  // 採用 removed the panel that had focus: put it on the block's heading (the notice is its next
  // stop, 復原 after it); without a heading around, on the notice itself.
  useEffect(() => {
    const head = ref.current?.closest(".ws-block")?.querySelector<HTMLElement>(".ws-block-head");
    (head ?? ref.current)?.focus();
  }, []);
  return (
    <div className="ws-accepted-notice" role="status" aria-live="polite" ref={ref} tabIndex={-1} lang="zh-Hant">
      <span>已採用 Manna 的修改。</span>{" "}
      <button
        type="button"
        className="secondary-button small-button"
        disabled={ctl.busy || ctl.running}
        onClick={() => void ctl.undoAccepted(blockId)}
      >
        復原
      </button>
    </div>
  );
}

// ---------------------------------------------------------------- what goes under a block

/**
 * Under one block: Manna's proposal (or that it is working), the form being filled in, the
 * notes on the block and what went wrong.
 */
export function BlockReviseArea({
  blockId,
  ctl,
  numberOf,
  draft,
  onDraftDone,
  teacher,
}: {
  blockId: string;
  ctl: BlockRevise;
  numberOf: NumberOf;
  draft: SheetSelection | null;
  onDraftDone: () => void;
  teacher?: boolean;
}) {
  const proposal = ctl.proposalOf(blockId);
  const notes = ctl.notesOf(blockId);
  const error = ctl.error && ctl.error.blockId === blockId ? ctl.error.message : null;
  const pictures = ctl.picturesOf(blockId);
  const accepted = ctl.justAccepted(blockId);
  if (!proposal && notes.length === 0 && !draft && !error && pictures.length === 0 && !accepted) return null;
  return (
    <div className="ws-revise-area" lang="zh-Hant">
      {proposal && <ProposalPanel proposal={proposal} ctl={ctl} teacher={teacher} />}
      {accepted && !proposal && <AcceptedNotice blockId={blockId} ctl={ctl} />}
      {pictures.length > 0 && (
        <div className="ws-proposal-pictures" role="status" aria-label="圖片的結果">
          <PictureOutcomeList outcomes={pictures} />
        </div>
      )}
      {draft && draft.block_id === blockId && (
        <NoteDraft
          key={`${draft.field}-${draft.item_id ?? ""}-${draft.start ?? ""}`}
          draft={draft}
          place={placeOf(
            {
              field: draft.field,
              anchor: { status: "ok", block_id: blockId, item_id: draft.item_id ?? null, start: null, end: null },
            },
            numberOf,
          )}
          ctl={ctl}
          onDone={onDraftDone}
        />
      )}
      {notes.map((n) => (
        <WorksheetNoteCard key={n.id} note={n} place={placeOf(n, numberOf)} ctl={ctl} />
      ))}
      <ErrorText message={error} />
    </div>
  );
}

/** 「依註記修改（n 則）」 for a block with open notes for Manna. */
export function ReviseByNotesButton({ blockId, ctl, disabled }: { blockId: string; ctl: BlockRevise; disabled?: boolean }) {
  const notes = openAiNotes(ctl.notesOf(blockId));
  if (notes.length === 0) return null;
  return (
    <button
      type="button"
      className="text-link is-plain is-gold"
      disabled={disabled || ctl.busy || ctl.running}
      onClick={() => void ctl.revise(blockId, { comment_ids: notes.map((n) => n.id) })}
    >
      依註記修改（{notes.length} 則）
    </button>
  );
}

/** Notes whose block is gone (a new generation made new blocks). */
export function LostNotes({ ctl }: { ctl: BlockRevise }) {
  const lost = ctl.comments.filter((c) => c.anchor.block_id === null);
  if (lost.length === 0) return null;
  return (
    <section className="anno-lost" aria-label="找不到位置的註記" lang="zh-Hant">
      <p className="quiet-note">這些註記原本標的區塊已經不在了（例如重新產生了整份學習單）。可以刪除，或留著參考。</p>
      {lost.map((n) => (
        <WorksheetNoteCard key={n.id} note={n} place="原本的區塊" ctl={ctl} />
      ))}
    </section>
  );
}
