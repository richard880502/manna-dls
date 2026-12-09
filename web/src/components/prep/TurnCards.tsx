import { LANGUAGE_CATEGORY_LABEL } from "../../lib/objectives";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errorMessage, ApiError } from "../../api/client";
import type {
  ActivityPlan,
  ActivityStep,
  PlanPartRef,
  PlanPartValue,
  PrepAskResult,
  PrepChatResult,
  PrepResources,
  PrepReviseResult,
  PrepTurn,
} from "../../api/types";
import { BLOOM_LABEL } from "../../lib/bloom";
import { useConfirmFocus } from "../../lib/useConfirmFocus";
import {
  OPTION_NAMES,
  PLAN_WORDS,
  changedBlocksLine,
  goalGroups,
  goalsText,
  KIND_LABEL,
  hasPrepare,
  paragraphsOf,
  planPartLabel,
  planPartValue,
  activityOf,
  planText,
  prepareText,
  reviewText,
  planStepText,
} from "../../lib/prep";
import { BloomChips } from "../worksheet/Bloom";
import { VersionHistoryDialog } from "../worksheet/VersionHistory";
import { PictureOutcomeList } from "./ImageAttach";
import { PlanPartAsk } from "./PlanPartAsk";
import { PlanPartEditor } from "./PlanPartEditor";
import { SectionTools } from "./SectionTools";

/** One part of a 課堂活動 while the card edits it (#351). */
type PartEdit = {
  target: PlanPartRef;
  /** This part's editor is open: it replaces the part's display and hides its tools row. */
  open: boolean;
  saving: boolean;
  error: string | null;
  /** 「問 Manna」 的建議：編輯區以它為起始值，而不是這一部分現有的內容。 */
  initial?: PlanPartValue;
  /** The 「編輯」 and 「問 Manna」 buttons of the part's tools row. */
  button: ReactNode;
  /** The note under the part when a save did not go through. */
  note?: ReactNode;
  /** 「問 Manna」 about this part, shown under its display while that part is asked about. */
  ask?: ReactNode;
  onStart: () => void;
  onSave: (after: PlanPartValue) => void;
  onCancel: () => void;
};

/** One part of a 課堂活動 the card has open (#351): its editor, or 「問 Manna」 about it. */
type OpenPart =
  | {
      ref: PlanPartRef;
      mode: "edit";
      before: PlanPartValue;
      /** 「問 Manna」 的建議：編輯區以它為起始值。 */
      initial?: PlanPartValue;
      /** 建議來自哪一次互動：存回去時說老師改過它。 */
      fromAsk?: number;
    }
  | { ref: PlanPartRef; mode: "ask" };

/** The card's key for a part: `goals`, `prepare`, `step-2`, `review`. */
function partKey(ref: PlanPartRef): string {
  return ref.part === "step" ? `step-${ref.index}` : ref.part;
}

/** A step's 分組 and 語言技能 as tags, then 分工, 教師巡視 and 鷹架 (version 4; nothing before). */
function StepSiop({ step }: { step: ActivityStep }) {
  const roles = step.roles ?? [];
  const skills = step.skills ?? [];
  const rows: Array<[string, string]> = [
    [PLAN_WORDS.monitoring, step.monitoring?.trim() ?? ""],
    [PLAN_WORDS.scaffolding, step.scaffolding?.trim() ?? ""],
  ];
  const hasTags = Boolean(step.grouping) || skills.length > 0;
  if (!hasTags && roles.length === 0 && rows.every(([, v]) => !v)) return null;
  return (
    <>
      {hasTags && (
        <p className="prep-step-tags">
          {step.grouping && (
            <span className="soft-tag prep-grouping" title={PLAN_WORDS.grouping}>
              {step.grouping}
            </span>
          )}
          {skills.length > 0 && (
            <span className="prep-skills" aria-label={`${PLAN_WORDS.skills}：${skills.join("、")}`}>
              {skills.map((s) => (
                <span key={s} className="prep-skill" aria-hidden="true">
                  {s}
                </span>
              ))}
            </span>
          )}
        </p>
      )}
      <dl className="prep-step-meta">
        {roles.length > 0 && (
          <div>
            <dt>{PLAN_WORDS.roles}</dt>
            <dd>
              <ul className="prep-roles">
                {roles.map((r) => (
                  <li key={`${r.role}-${r.task}`}>
                    <strong>{r.role}</strong>：{r.task}
                  </li>
                ))}
              </ul>
            </dd>
          </div>
        )}
        {rows
          .filter(([, v]) => v)
          .map(([label, value]) => (
            <div key={label}>
              <dt>{label}</dt>
              <dd>{value}</dd>
            </div>
          ))}
      </dl>
    </>
  );
}

/** 課前準備 (version 4): 關鍵字彙, 教材與教具, 高層次問題, 背景連結. */
function PlanPrepare({ plan, interactionId, edit }: {
  plan: ActivityPlan;
  interactionId: number | null;
  /** Set when the card can edit this part (#351): the 「編輯」 button, the editor and the note. */
  edit?: PartEdit;
}) {
  const words = plan.key_vocabulary ?? [];
  const materials = plan.materials ?? [];
  const questions = plan.higher_order_questions ?? [];
  const background = plan.background?.trim() ?? "";
  return (
    <section className="prep-section prep-prepare" aria-label={PLAN_WORDS.prepare}>
      <h4 className="prep-subhead">{PLAN_WORDS.prepare}</h4>
      {edit?.open ? (
        <PlanPartEditor
          plan={plan}
          target={edit.target}
          initial={edit.initial}
          saving={edit.saving}
          error={edit.error}
          onSave={edit.onSave}
          onCancel={edit.onCancel}
        />
      ) : (
        <>
          <dl className="prep-plan-fields">
            {background && (
              <div>
                <dt>{PLAN_WORDS.background}</dt>
                <dd>{background}</dd>
              </div>
            )}
            {words.length > 0 && (
              <div>
                <dt>{PLAN_WORDS.keyVocabulary}</dt>
                <dd>
                  <ul className="prep-words">
                    {words.map((w) => (
                      <li key={w.word}>
                        <span lang="en" className="prep-word">
                          {w.word}
                        </span>
                        <span className="prep-word-zh">{w.zh}</span>
                      </li>
                    ))}
                  </ul>
                </dd>
              </div>
            )}
            {materials.length > 0 && (
              <div>
                <dt>{PLAN_WORDS.materials}</dt>
                <dd>{materials.join("、")}</dd>
              </div>
            )}
            {questions.length > 0 && (
              <div>
                <dt>{PLAN_WORDS.questions}</dt>
                <dd>
                  <ol className="prep-questions">
                    {questions.map((q) => (
                      <li key={q.question}>
                        <span lang="en">{q.question}</span>
                        <span className="soft-tag prep-question-level">{BLOOM_LABEL[q.bloom]}</span>
                      </li>
                    ))}
                  </ol>
                </dd>
              </div>
            )}
          </dl>
          <SectionTools name={PLAN_WORDS.prepare} text={prepareText(plan)} interactionId={interactionId}>
            {edit?.button}
          </SectionTools>
        </>
      )}
      {edit?.note}
    </section>
  );
}

/**
 * 規劃教學活動: the goals as a table, then each step as a card, as on 築學網. The goals come in
 * two labelled groups, 內容目標 and 語言目標, each goal in Chinese with its English under it; a
 * 語言目標 (version 4) shows its kind and how it serves its 內容目標 (「學生要用……，才能……」), and a
 * goal the teacher gave is marked. A plan made before the groups shows its goals as one list, as
 * before.
 *
 * Version 4 (SIOP A6) adds 課前準備 (背景連結, 關鍵字彙, 教材與教具, 高層次問題) above the steps,
 * each step's 分組, 語言技能, 分工, 教師巡視 and 鷹架, and 複習與評量 below them. A plan made
 * before shows none of these.
 *
 * With `edit`, each part has an 「編輯」 button and is saved on its own, and a 「問 Manna」 button that
 * asks about that part (#351).
 */
export function ActivityCard({ plan, interactionId, edit }: {
  plan: ActivityPlan;
  interactionId: number | null;
  edit?: {
    sessionId: number;
    turnId: number;
    /** The conversation is busy (a turn runs): nothing can be edited. */
    locked: boolean;
    /** After a save: the page reads the session again. */
    refresh: () => void;
    /** 頁面上這一輪的 plan_edited_at：比剛存好的舊時，卡片先顯示剛存好的內容。 */
    editedAt?: string | null;
  };
}) {
  const [open, setOpen] = useState<OpenPart | null>(null);
  /** The plan a save returned, shown until the page's `editedAt` catches up with it. */
  const [saved, setSaved] = useState<{ plan: ActivityPlan; editedAt: string } | null>(null);
  const [conflict, setConflict] = useState<{ key: string; message: string } | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const root = useRef<HTMLDivElement>(null);
  /** The part whose 「編輯」／「問 Manna」 button takes the focus back after a save or a close. */
  const [focusAfter, setFocusAfter] = useState<{ key: string; ask?: boolean } | null>(null);

  // The saved plan is shown while the page's `editedAt` is missing or older than the saved one;
  // once the page has caught up (or a later edit came from elsewhere) the prop wins.
  const pageEditedAt = Date.parse(edit?.editedAt ?? "");
  const savedEditedAt = saved ? Date.parse(saved.editedAt) : 0;
  const shownPlan = saved && (Number.isNaN(pageEditedAt) || pageEditedAt < savedEditedAt) ? saved.plan : plan;
  const cited = new Map(shownPlan.curriculum.map((c) => [c.code, c.text]));
  const groups = goalGroups(shownPlan);
  const review = reviewText(shownPlan);
  const openKey = open ? partKey(open.ref) : null;

  // After a save or a close the focus goes back to that part's button; the effect only moves focus.
  useEffect(() => {
    if (!focusAfter) return;
    const selector = focusAfter.ask ? `[data-plan-ask="${focusAfter.key}"]` : `[data-plan-edit="${focusAfter.key}"]`;
    root.current?.querySelector<HTMLButtonElement>(selector)?.focus();
  }, [focusAfter]);

  function startEdit(target: PlanPartRef, initial?: PlanPartValue, fromAsk?: number, before?: PlanPartValue) {
    setConflict(null);
    setError(null);
    setOpen({
      ref: target,
      mode: "edit",
      // 「改一改再存」 keeps the `before` Manna answered from, so a change made elsewhere since asking
      // gives a 409 instead of being overwritten.
      before: before ?? planPartValue(shownPlan, target),
      ...(initial === undefined ? {} : { initial }),
      ...(fromAsk === undefined ? {} : { fromAsk }),
    });
  }

  function startAsk(target: PlanPartRef) {
    setConflict(null);
    setError(null);
    setOpen({ ref: target, mode: "ask" });
  }

  /** Close the open part and put the focus back on its 「編輯」 button. */
  function closeEdit() {
    if (open) {
      // 取消 the editor 「改一改再存」 opened: the proposal is declined, as with 不要.
      if (open.mode === "edit" && open.fromAsk !== undefined) {
        void api.sendDecision(open.fromAsk, { decision: "reject" }).catch(() => undefined);
      }
      setFocusAfter({ key: partKey(open.ref) });
    }
    setOpen(null);
  }

  /** Close 「問 Manna」 and put the focus back on that part's 「問 Manna」 button. */
  function closeAsk() {
    if (open) setFocusAfter({ key: partKey(open.ref), ask: true });
    setOpen(null);
  }

  /**
   * Save one part. `ask`: the save comes from 「問 Manna」 — an error is thrown back so PlanPartAsk
   * shows it, and the focus goes back to that part's 「問 Manna」.
   */
  async function savePart(
    current: { ref: PlanPartRef; before: PlanPartValue; fromAsk?: { interaction_id: number; edited: boolean } },
    after: PlanPartValue,
    ask = false,
  ): Promise<boolean> {
    if (!edit) return false;
    setSaving(true);
    setError(null);
    try {
      const turn = await api.savePlanPart(edit.sessionId, edit.turnId, {
        ...current.ref,
        before: current.before,
        after,
        ...(current.fromAsk ? { from_ask: current.fromAsk } : {}),
      });
      const next = activityOf(turn);
      if (next && turn.plan_edited_at) setSaved({ plan: next, editedAt: turn.plan_edited_at });
      setOpen(null);
      setFocusAfter({ key: partKey(current.ref), ask });
      edit.refresh();
      return true;
    } catch (err) {
      if (err instanceof ApiError && err.status === 409) {
        setOpen(null);
        setFocusAfter({ key: partKey(current.ref), ask });
        setConflict({ key: partKey(current.ref), message: errorMessage(err) });
        edit.refresh();
        return false;
      }
      if (ask) throw err;
      setError(errorMessage(err));
      return false;
    } finally {
      setSaving(false);
    }
  }

  const editButton = (key: string, target: PlanPartRef) =>
    edit && (
      <button
        type="button"
        className="text-link is-plain"
        aria-label={`編輯${planPartLabel(shownPlan, target)}`}
        disabled={edit.locked || open !== null}
        data-plan-edit={key}
        onClick={() => startEdit(target)}
      >
        編輯
      </button>
    );

  const askButton = (key: string, target: PlanPartRef) =>
    edit && (
      <button
        type="button"
        className="text-link is-plain is-gold"
        aria-label={`問 Manna：${planPartLabel(shownPlan, target)}`}
        data-plan-ask={key}
        disabled={edit.locked || open !== null}
        onClick={() => startAsk(target)}
      >
        {PLAN_WORDS.ask}
      </button>
    );

  /** 「問 Manna」 about one part: under its display while that part is asked about. */
  const askFor = (key: string, target: PlanPartRef): ReactNode =>
    edit && openKey === key && open && open.mode === "ask" ? (
      <PlanPartAsk
        plan={shownPlan}
        target={target}
        sessionId={edit.sessionId}
        turnId={edit.turnId}
        onAdopt={async (answer) => {
          await savePart(
            { ref: target, before: answer.before, fromAsk: { interaction_id: answer.interaction_id, edited: false } },
            answer.after,
            true,
          );
        }}
        onEditProposal={(answer) => startEdit(target, answer.after, answer.interaction_id, answer.before)}
        onClose={closeAsk}
      />
    ) : null;

  const editorFor = (key: string, target: PlanPartRef): PartEdit => ({
    target,
    open: openKey === key && open?.mode === "edit",
    saving,
    error,
    initial: open && open.mode === "edit" ? open.initial : undefined,
    button: (
      <>
        {editButton(key, target)}
        {askButton(key, target)}
      </>
    ),
    note: conflict && conflict.key === key ? <p className="quiet-note" role="alert">{conflict.message}</p> : undefined,
    ask: askFor(key, target),
    onStart: () => startEdit(target),
    onSave: (after) => {
      if (open && open.mode === "edit") {
        void savePart({
          ref: open.ref,
          before: open.before,
          fromAsk: open.fromAsk === undefined ? undefined : { interaction_id: open.fromAsk, edited: true },
        }, after);
      }
    },
    onCancel: closeEdit,
  });

  const goalsEdit = editorFor("goals", { part: "goals" });
  const prepareEdit = editorFor("prepare", { part: "prepare" });
  const reviewEdit = editorFor("review", { part: "review" });

  return (
    <div ref={root} className="prep-activity">
      {/* 複製全部: the whole plan in one go, each part as its own 複製 writes it (no rating: each part has its own). */}
      <div className="prep-activity-head">
        {plan.title.trim() && <h3 className="prep-result-title">{plan.title}</h3>}
        <SectionTools name="整份課堂活動" copyLabel="複製全部" text={planText(shownPlan)} interactionId={null} />
      </div>
      {groups.length > 0 && (
        <section className="prep-section" aria-label="學習目標">
          {goalsEdit.open ? (
            <PlanPartEditor
              plan={shownPlan}
              target={goalsEdit.target}
              initial={goalsEdit.initial}
              saving={goalsEdit.saving}
              error={goalsEdit.error}
              onSave={goalsEdit.onSave}
              onCancel={goalsEdit.onCancel}
            />
          ) : (
            <>
              <table className="prep-goals">
                <thead>
                  <tr>
                    <th scope="col">目標</th>
                    <th scope="col">對應課綱</th>
                  </tr>
                </thead>
                {groups.map((group) => (
                  <tbody key={group.kind ?? "goals"} aria-label={group.label ?? undefined}>
                    {group.label && (
                      <tr className="prep-goal-group">
                        <th scope="rowgroup" colSpan={2}>
                          {group.label}
                          <span className="prep-goal-hint">{group.hint}</span>
                        </th>
                      </tr>
                    )}
                    {group.goals.map((g, i) => (
                      // oxlint-disable-next-line react/no-array-index-key -- goals have no id; order is the identity
                      <tr key={i}>
                        <td>
                          {(g.category || g.fromTeacher) && (
                            <span className="prep-goal-tags">
                              {g.category && <span className="soft-tag">{LANGUAGE_CATEGORY_LABEL[g.category]}</span>}
                              {g.fromTeacher && <span className="soft-tag prep-from-teacher">{PLAN_WORDS.fromTeacher}</span>}
                            </span>
                          )}
                          {g.zh.trim() && <span className="prep-goal-zh">{g.zh}</span>}
                          {g.en.trim() && (
                            <span className="prep-goal-en" lang="en">
                              {g.en}
                            </span>
                          )}
                          {g.relation.trim() && (
                            <span className="prep-goal-relation">
                              {g.supports !== null && (
                                <span className="prep-goal-supports">{PLAN_WORDS.supports(g.supports)}：</span>
                              )}
                              {g.relation}
                            </span>
                          )}
                        </td>
                        <td>
                          <span className="prep-codes">
                            {g.curriculum_codes.map((code) => (
                              <code key={code} className="prep-code" title={cited.get(code)}>
                                {code}
                              </code>
                            ))}
                          </span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                ))}
              </table>
              <SectionTools name="學習目標" text={goalsText(shownPlan)} interactionId={interactionId}>
                {goalsEdit.button}
              </SectionTools>
              {goalsEdit.ask}
            </>
          )}
          {goalsEdit.note}
        </section>
      )}

      {(hasPrepare(shownPlan) || (edit && shownPlan.key_vocabulary !== undefined)) && (
        <>
          <PlanPrepare plan={shownPlan} interactionId={interactionId} edit={prepareEdit} />
          {/* 課前準備 is drawn by PlanPrepare, so its 「問 Manna」 goes under the section. */}
          {prepareEdit.ask}
        </>
      )}

      <ol className="prep-steps">
        {shownPlan.steps.map((step, i) => {
          const stepEdit = editorFor(`step-${i}`, { part: "step", index: i });
          return (
            // oxlint-disable-next-line react/no-array-index-key -- a plan's steps have no id; order is the identity
            <li key={i} className="prep-step">
              <section aria-label={`${step.phase}：${step.title}`}>
                {stepEdit.open ? (
                  <PlanPartEditor
                    plan={shownPlan}
                    target={stepEdit.target}
                    initial={stepEdit.initial}
                    saving={stepEdit.saving}
                    error={stepEdit.error}
                    onSave={stepEdit.onSave}
                    onCancel={stepEdit.onCancel}
                  />
                ) : (
                  <>
                    <p className="prep-step-head">
                      <span className="soft-tag prep-phase">{step.phase}</span>
                      <strong>{step.title}</strong>
                      <span className="prep-minutes">{step.minutes} 分鐘</span>
                      <BloomChips levels={step.bloom} label={`「${step.title}」的 Bloom 層次`} />
                    </p>
                    {step.idea.trim() && (
                      <div className="prep-idea">
                        <p className="prep-idea-label">教學思路</p>
                        <p className="prep-pre">{step.idea}</p>
                      </div>
                    )}
                    <StepSiop step={step} />
                    {step.options.length > 0 && (
                      <ul className="prep-options">
                        {step.options.map((o, j) => (
                          // oxlint-disable-next-line react/no-array-index-key -- options are numbered 選項一／二／三
                          <li key={j} className="prep-option">
                            <p className="prep-step-head">
                              <span className="soft-tag">{OPTION_NAMES[j] ?? `選項 ${j + 1}`}</span>
                              <strong>{o.title}</strong>
                              <span className="prep-minutes">{o.minutes} 分鐘</span>
                            </p>
                            <p className="prep-pre">{o.idea}</p>
                            {o.script.length > 0 && (
                              <details className="prep-more">
                                <summary>展開查看建議腳本</summary>
                                <ul className="prep-script" lang="en">
                                  {o.script.map((line) => (
                                    <li key={line}>{line}</li>
                                  ))}
                                </ul>
                              </details>
                            )}
                          </li>
                        ))}
                      </ul>
                    )}
                    {step.script.length > 0 && (
                      <details className="prep-more">
                        <summary>展開查看建議腳本</summary>
                        <ul className="prep-script" lang="en">
                          {step.script.map((line) => (
                            <li key={line}>{line}</li>
                          ))}
                        </ul>
                      </details>
                    )}
                    {step.stuck_tip.trim() && (
                      <details className="prep-more">
                        <summary>卡住了怎麼辦</summary>
                        <p className="prep-pre">{step.stuck_tip}</p>
                      </details>
                    )}
                    <SectionTools name={`「${step.title}」`} text={planStepText(step)} interactionId={interactionId}>
                      {stepEdit.button}
                    </SectionTools>
                    {stepEdit.ask}
                  </>
                )}
                {stepEdit.note}
              </section>
            </li>
          );
        })}
      </ol>

      {(review || (edit && shownPlan.review !== undefined)) && (
        <section className="prep-section prep-review" aria-label={PLAN_WORDS.reviewAssessment}>
          <h4 className="prep-subhead">{PLAN_WORDS.reviewAssessment}</h4>
          {reviewEdit.open ? (
            <PlanPartEditor
              plan={shownPlan}
              target={reviewEdit.target}
              initial={reviewEdit.initial}
              saving={reviewEdit.saving}
              error={reviewEdit.error}
              onSave={reviewEdit.onSave}
              onCancel={reviewEdit.onCancel}
            />
          ) : (
            <>
              <dl className="prep-plan-fields">
                {shownPlan.review?.trim() && (
                  <div>
                    <dt>{PLAN_WORDS.review}</dt>
                    <dd>{shownPlan.review.trim()}</dd>
                  </div>
                )}
                {shownPlan.assessment?.trim() && (
                  <div>
                    <dt>{PLAN_WORDS.assessment}</dt>
                    <dd>{shownPlan.assessment.trim()}</dd>
                  </div>
                )}
              </dl>
              <SectionTools name={PLAN_WORDS.reviewAssessment} text={review} interactionId={interactionId}>
                {reviewEdit.button}
              </SectionTools>
              {reviewEdit.ask}
            </>
          )}
          {reviewEdit.note}
        </section>
      )}
    </div>
  );
}

/** 找教學資源: curriculum rows, the teacher's own materials, and the note. */
export function ResourcesCard({
  resources,
  onOpenMaterial,
}: {
  resources: PrepResources;
  onOpenMaterial: (id: number) => void;
}) {
  return (
    <div className="prep-resources">
      {resources.curriculum.length > 0 && (
        <section className="prep-section" aria-label="課綱條目">
          <h3 className="prep-result-title">課綱條目</h3>
          <ul className="prep-curriculum">
            {resources.curriculum.map((c) => (
              <li key={c.code}>
                <code className="prep-code">{c.code}</code>
                <span>{c.text}</span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {resources.materials.length > 0 && (
        <section className="prep-section" aria-label="你的教材">
          <h3 className="prep-result-title">你的教材</h3>
          <ul className="prep-material-links">
            {resources.materials.map((m) => (
              <li key={m.id}>
                <button type="button" className="text-link" onClick={() => onOpenMaterial(m.id)}>
                  {m.title.trim() || "未命名教材"}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {resources.note && <p className="quiet-note">{resources.note}</p>}
    </div>
  );
}

/** 直接問 AI: the answer, with the follow-up questions as chips. */
export function AskCard({
  result,
  interactionId,
  disabled,
  onFollowUp,
}: {
  result: PrepAskResult;
  interactionId: number | null;
  disabled: boolean;
  onFollowUp: (question: string) => void;
}) {
  return (
    <div className="prep-answer">
      <p className="prep-pre">{result.answer}</p>
      <SectionTools name="這個回答" text={result.answer} interactionId={interactionId} />
      <FollowUps questions={result.follow_ups} disabled={disabled} onFollowUp={onFollowUp} />
    </div>
  );
}

/** A revision by typed instruction: Manna's reply and which blocks changed in which version. */
export function ReviseCard({
  result,
  labels,
  interactionId,
}: {
  result: PrepReviseResult;
  labels: Record<string, string> | undefined;
  interactionId: number | null;
}) {
  return (
    <div className="prep-answer">
      <p className="prep-pre">{result.reply}</p>
      <PictureOutcomeList outcomes={result.pictures} />
      {result.changed_block_ids.length > 0 && (
        <p className="prep-changed" role="status">
          已修改：{changedBlocksLine(result.changed_block_ids, labels)}
          {result.version_no !== null ? `（第 ${result.version_no} 版）` : ""}
        </p>
      )}
      <SectionTools name="這次修改" text={result.reply} interactionId={interactionId} />
    </div>
  );
}

/**
 * A worksheet turn as the conversation shows it: its title, version and state, and a way to put it
 * in the pane beside the conversation (the preview itself is not repeated here).
 */
export function WorksheetTurnCard({
  turn,
  current,
  split,
  narrow,
  onShow,
}: {
  turn: PrepTurn;
  current: boolean;
  split: boolean;
  narrow: boolean;
  onShow: () => void;
}) {
  const ref = turn.worksheet;
  const running = turn.status === "running" || (ref?.running ?? false);
  const title = ref?.title.trim() || KIND_LABEL[turn.kind];
  return (
    <div className="prep-sheet-summary">
      <p className="prep-sheet-summary-line">
        <strong>{title}</strong>
        {ref && <span className="soft-tag">第 {ref.version_no} 版</span>}
        <span className="quiet-note">{running ? "Manna 正在做…" : turn.status === "failed" ? "沒有完成" : "做好了"}</span>
      </p>
      {ref &&
        (current && !narrow ? (
          <p className="quiet-note">已顯示在左邊</p>
        ) : (
          <button type="button" className="text-link" onClick={onShow}>
            {narrow ? "去看學習單" : "在左邊看"}
          </button>
        ))}
      {!ref && running && split && narrow && (
        <button type="button" className="text-link" onClick={onShow}>
          去看學習單
        </button>
      )}
    </div>
  );
}

/**
 * 備課對話 (tool chat): Manna's answer in paragraphs, the follow-up questions, what this turn
 * changed in the worksheet (with 復原這一輪, confirmed in the page), and what could not be changed.
 */
export function ChatCard({
  result,
  interactionId,
  disabled,
  onFollowUp,
  onUndo,
  onShowBlock,
  onShowSheet,
  worksheetId,
  onVersionRestored,
}: {
  result: PrepChatResult;
  interactionId: number | null;
  disabled: boolean;
  onFollowUp: (question: string) => void;
  /** Undoes the turn; rejects with the server's reason (409) when it cannot. */
  onUndo: () => Promise<void>;
  /** A change was clicked: the worksheet preview scrolls to that block. */
  onShowBlock: (blockId: string) => void;
  /** Narrow screens only: the worksheet is another tab, so offer to go there after a change. */
  onShowSheet?: (firstBlockId: string | null) => void;
  /** The worksheet this turn changed; with it, 「產生了第 N 版」 opens 版本紀錄 at that version. */
  worksheetId?: number | null;
  /** 版本紀錄 restored a version from here: the page reads the worksheet again. */
  onVersionRestored?: () => void;
}) {
  const [historyOpen, setHistoryOpen] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [undoing, setUndoing] = useState(false);
  const answerRef = useRef<HTMLDivElement>(null);
  // 復原 opens on 不復原; cancelling returns to the button; once undone the card itself takes focus.
  const { triggerRef, safeRef } = useConfirmFocus(confirming, () => answerRef.current);
  const [undoError, setUndoError] = useState<string | null>(null);
  const changes = result.changes ?? [];
  const notApplied = result.not_applied ?? [];
  const followUps = result.follow_ups ?? [];

  async function undo() {
    setUndoing(true);
    setUndoError(null);
    try {
      await onUndo();
      setConfirming(false);
    } catch (err) {
      setUndoError(errorMessage(err));
      setConfirming(false);
    } finally {
      setUndoing(false);
    }
  }

  return (
    <div className="prep-answer prep-chat" ref={answerRef} tabIndex={-1}>
      {paragraphsOf(result.answer).map((p, i) => (
        // oxlint-disable-next-line react/no-array-index-key -- paragraphs have no id; order is the identity
        <p key={i} className="prep-pre">
          {p}
        </p>
      ))}
      {changes.length > 0 && (
        <section className="prep-section prep-chat-changes" aria-label="這一輪改了">
          <h4 className="prep-subhead">這一輪改了</h4>
          <ul className="prep-changed-list">
            {changes.map((c, i) => (
              // oxlint-disable-next-line react/no-array-index-key -- a label can repeat; order is the identity
              <li key={i}>
                {c.block_id ? (
                  <button type="button" className="text-link" onClick={() => onShowBlock(c.block_id!)}>
                    {c.label}
                  </button>
                ) : (
                  <strong>{c.label}</strong>
                )}
                ：{c.summary}
              </li>
            ))}
          </ul>
          {result.version_no !== null &&
            (worksheetId ? (
              <button type="button" className="text-link" onClick={() => setHistoryOpen(true)}>
                產生了第 {result.version_no} 版
              </button>
            ) : (
              <p className="quiet-note">已存成第 {result.version_no} 版。</p>
            ))}
          {onShowSheet && (
            <button
              type="button"
              className="text-link"
              onClick={() => onShowSheet(changes.find((c) => c.block_id)?.block_id ?? null)}
            >
              學習單已更新，去看
            </button>
          )}
        </section>
      )}
      {notApplied.length > 0 && (
        <ul className="prep-not-applied">
          {notApplied.map((n, i) => (
            // oxlint-disable-next-line react/no-array-index-key -- a label can repeat; order is the identity
            <li key={i}>
              沒有改成：{n.label}（{n.reason}）
            </li>
          ))}
        </ul>
      )}
      {result.version_no !== null && result.undoable && (
        <div className="prep-undo">
          {confirming ? (
            <span role="group" aria-label="確認復原">
              復原這一輪的修改？學習單會回到改之前的樣子（會存成新的一版）。
              <button
                type="button"
                className="text-link is-danger"
                aria-disabled={undoing || undefined}
                onClick={() => {
                  if (!undoing) void undo();
                }}
              >
                確定復原
              </button>
              <button
                type="button"
                className="text-link is-plain"
                ref={safeRef}
                aria-disabled={undoing || undefined}
                onClick={() => {
                  if (!undoing) setConfirming(false);
                }}
              >
                不復原
              </button>
            </span>
          ) : (
            <button
              type="button"
              className="secondary-button small-button"
              ref={triggerRef}
              disabled={disabled}
              onClick={() => setConfirming(true)}
            >
              復原這一輪
            </button>
          )}
        </div>
      )}
      {historyOpen && worksheetId && result.version_no !== null && (
        <VersionHistoryDialog
          worksheetId={worksheetId}
          initialVersionNo={result.version_no}
          onClose={() => setHistoryOpen(false)}
          onRestored={() => {
            setHistoryOpen(false);
            onVersionRestored?.();
          }}
        />
      )}
      {result.undone && <p className="quiet-note">這一輪的修改已經復原。</p>}
      {undoError && (
        <p className="error-text" role="alert">
          {undoError}
        </p>
      )}
      <SectionTools name="這個回答" text={result.answer} interactionId={interactionId} />
      <FollowUps questions={followUps} disabled={disabled} onFollowUp={onFollowUp} />
    </div>
  );
}

/**
 * 接著可以問：Manna's suggested next questions under an answer (#330). They are what a teacher
 * presses most, so they are Manna's gold chips under a label, one per line (a long one wraps
 * without making its neighbours uneven), set apart from the quiet 複製／有幫助／不合用 above.
 */
function FollowUps({
  questions,
  disabled,
  onFollowUp,
}: {
  questions: string[];
  disabled: boolean;
  onFollowUp: (question: string) => void;
}) {
  if (questions.length === 0) return null;
  return (
    <div className="prep-follow-ups">
      <p className="prep-next-label" aria-hidden="true">
        接著可以問：
      </p>
      <div className="prep-chips is-stacked" role="group" aria-label="接著問">
        {questions.map((q) => (
          <button key={q} type="button" className="prep-chip" disabled={disabled} onClick={() => onFollowUp(q)}>
            {q}
          </button>
        ))}
      </div>
    </div>
  );
}
