import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { api, errorMessage } from "../../api/client";
import { QUESTION_IDS, type CoreQuestion, type CoreRevision as Revision, type QuestionId } from "../../api/types";
import { useDocumentTitle } from "../../lib/useDocumentTitle";
import { dateTime } from "../../lib/time";
import { FALLBACK_QUESTIONS, type FocusState } from "../../lib/core";
import { REVISION_HINT, buildRevisionDraft, linkKey, linkSet, revisionFocuses } from "../../lib/coreRevision";
import { ErrorText, Loading, Notice } from "../common";
import { useLeaveGuard, LeaveConfirm } from "../LeaveGuard";
import { HeadlineDialog } from "./HeadlineDialog";
import { RevisionCell } from "./RevisionCell";

/** 教完後修訂單元想法: start, edit next to the pre-teaching answers, tick bookmarks, finish. */
export function CoreRevision({ unitId }: { unitId: number }) {
  useDocumentTitle("修訂單元想法");
  const [revision, setRevision] = useState<Revision | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [questions, setQuestions] = useState<CoreQuestion[]>(FALLBACK_QUESTIONS);
  const [unitTitle, setUnitTitle] = useState("");
  const [focuses, setFocuses] = useState<FocusState[]>([]);
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const [dirty, setDirty] = useState(false);
  const returnRef = useRef<HTMLButtonElement>(null);
  const guard = useLeaveGuard(dirty);

  function adopt(next: Revision) {
    setRevision(next);
    setFocuses(revisionFocuses(next));
    setTicked(linkSet(next.links));
    setDirty(false);
  }

  useEffect(() => {
    let alive = true;
    api.getUnit(unitId).then((u) => alive && setUnitTitle(u.title)).catch(() => undefined);
    api
      .coreQuestions()
      .then((qs) => alive && Array.isArray(qs) && qs.length > 0 && setQuestions(qs))
      .catch(() => undefined);
    api
      .getCoreRevision(unitId)
      .then((r) => alive && adopt(r))
      .catch((err: unknown) => alive && setLoadError(errorMessage(err)));
    return () => {
      alive = false;
    };
  }, [unitId]);

  async function act(work: () => Promise<void>) {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      await work();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  const start = () => act(async () => adopt(await api.startCoreRevision(unitId)));

  const save = async () => adopt(await api.saveCoreRevisionDraft(unitId, buildRevisionDraft(focuses, ticked)));

  /** Saves the draft for the leave guard; resolves to an error message, or null when saved. */
  const saveDraft = async (): Promise<string | null> => {
    try {
      await save();
      guard.release();
      return null;
    } catch (err) {
      return errorMessage(err);
    }
  };

  const saveOnly = () =>
    act(async () => {
      await save();
      guard.release();
      setMessage("已存起來，可以之後再回來繼續。");
    });

  async function finish(headline: string | null) {
    await save();
    adopt(
      await api.completeCoreRevision(unitId, headline ? { headline } : { skipped: true }),
    );
    guard.release();
    setAsking(false);
  }

  function edit(focusKey: string, q: QuestionId, answer: string) {
    setDirty(true);
    setFocuses((prev) =>
      prev.map((f) =>
        f.key === focusKey
          ? {
              ...f,
              cells: {
                ...f.cells,
                [q]: {
                  ...f.cells[q],
                  answer,
                  noIdea: false,
                  // The teacher changed the AI text, so it is no longer a straight adoption.
                  contentSource:
                    f.cells[q].contentSource === "adopted_ai_example"
                      ? "modified_ai_example"
                      : f.cells[q].contentSource,
                },
              },
            }
          : f,
      ),
    );
  }

  function tick(focusId: number, q: QuestionId, eventId: number, on: boolean) {
    setDirty(true);
    setTicked((prev) => {
      const next = new Set(prev);
      const key = linkKey(focusId, q, eventId);
      if (on) next.add(key);
      else next.delete(key);
      return next;
    });
  }

  const back = (
    <p className="crumbs">
      <Link to={`/units/${unitId}/core`}>回到單元想法</Link>
    </p>
  );

  if (loadError)
    return (
      <>
        {back}
        <ErrorText message={loadError} />
      </>
    );
  if (!revision) return <Loading />;

  if (revision.status === "none") {
    return (
      <section aria-labelledby="revision-heading">
        {back}
        <div className="page-head">
          <h1 id="revision-heading">教完了，修訂單元想法</h1>
          <p>{unitTitle && `「${unitTitle}」`}教完之後，把教之前寫的想法回頭看一次，改成下次再教時你想用的版本。教之前寫的不會被改掉。</p>
          <p className="quiet-note">{REVISION_HINT}</p>
        </div>
        <ErrorText message={error} />
        <button type="button" className="primary-button" disabled={busy} onClick={() => void start()}>
          開始修訂
        </button>
      </section>
    );
  }

  if (revision.status === "completed" && revision.version) {
    const v = revision.version;
    return (
      <section aria-labelledby="revision-heading">
        {back}
        <div className="page-head">
          <h1 id="revision-heading">修訂完成</h1>
          <p className="quiet-note">完成於 {dateTime(v.completed_at)}</p>
          {v.headline && <p className="growth-headline">「{v.headline}」</p>}
        </div>
        <ErrorText message={error} />
        <div className="button-row">
          <Link className="primary-button" to={`/units/${unitId}/core?changes=1`}>
            看這次的改動
          </Link>
          <button type="button" className="text-link is-plain" disabled={busy} onClick={() => void start()}>
            再修訂一次
          </button>
        </div>
      </section>
    );
  }

  return (
    <section aria-labelledby="revision-heading">
      {back}
      <div className="page-head">
        <h1 id="revision-heading">修訂單元想法</h1>
        <p className="quiet-note">
          左邊是教之前寫的，右邊改成下次再教的版本；不想改的題目不用動。{REVISION_HINT}
        </p>
      </div>
      {focuses.map((f) => (
        <div key={f.key} className="focus-card revision-focus">
          <h2 className="revision-focus-title">{f.big_idea.trim() || "（學習重點）"}</h2>
          <div className="core-cells">
            {QUESTION_IDS.map((q) => {
              const question = questions.find((x) => x.id === q);
              if (!question || f.id === undefined) return null;
              return (
                <RevisionCell
                  key={q}
                  question={question}
                  focusId={f.id}
                  cellId={`rev-${f.key}-${q}`}
                  before={revision.before[String(f.id)]?.[q] ?? ""}
                  cell={f.cells[q]}
                  bookmarks={revision.bookmarks}
                  ticked={ticked}
                  onAnswer={(value) => edit(f.key, q, value)}
                  onTick={(eventId, on) => tick(f.id as number, q, eventId, on)}
                />
              );
            })}
          </div>
        </div>
      ))}
      <ErrorText message={error} />
      {message && <Notice tone="success">{message}</Notice>}
      <div className="button-row">
        <button ref={returnRef} type="button" className="primary-button" disabled={busy} onClick={() => setAsking(true)}>
          完成修訂
        </button>
        <button type="button" className="text-link is-plain" disabled={busy} onClick={() => void saveOnly()}>
          先存起來
        </button>
      </div>
      {asking && <HeadlineDialog onDone={finish} onClose={() => setAsking(false)} />}
      <LeaveConfirm guard={guard} message="離開這頁，還沒存起來的修訂就會遺失。" onSave={saveDraft} />
    </section>
  );
}
