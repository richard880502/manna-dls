import { clock, dateTime } from "../lib/time";
import { InlineConfirm } from "../components/InlineConfirm";
import { Tabs } from "../components/Tabs";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { Link, useParams, useSearchParams } from "react-router";
import { ApiError, api, errorMessage } from "../api/client";
import type {
  AiResult,
  AssistLevel,
  CoreAssistOutput,
  CoreQuestion,
  CoreVersion,
  PrepRoute,
  QuestionId,
  Thumbs,
  Unit,
} from "../api/types";
import { ErrorText, Loading, Notice, PrivacyHint } from "../components/common";
import { CoreCell } from "../components/core/CoreCell";
import { CoreChanges } from "../components/core/CoreChanges";
import { CoreRevision } from "../components/core/CoreRevision";
import { RevisionEntry } from "../components/core/RevisionEntry";
import { HelpPanel, type HelpState } from "../components/core/HelpPanel";
import { FollowUpPrompt, type FollowUpState } from "../components/core/FollowUpPrompt";
import { UnitTypePicker } from "../components/core/UnitTypePicker";
import { useApp } from "../context/AppContext";
import { useActiveClass } from "../context/useActiveClass";
import {
  CORE_PRE_QUESTION,
  FALLBACK_QUESTIONS,
  MAX_FOCUSES,
  buildDraft,
  emptyFocus,
  focusFromServer,
  type CellState,
  type FocusState,
} from "../lib/core";
import { PREP_ROUTE_LABELS, ROUTE_CORE_HIGHLIGHTS, effectiveRoute } from "../lib/preferences";
import { logScaffold } from "../lib/scaffold";
import { useAutosave } from "../lib/useAutosave";
import { useDocumentTitle } from "../lib/useDocumentTitle";

const ROUTE_CORE_NOTES: Record<PrepRoute, string> = {
  goal: "建議先寫標示「建議先寫」的 Q1–Q3：學生要學會什麼、為什麼要學、這次先不教什麼。其他題可以之後再補。",
  material: "從教材候選重點放進來的重要概念會出現在這裡；你可以改寫、移除，或自己新增。",
  student: "建議先寫標示「建議先寫」的 Q5、Q6：學生可能怎麼想或誤解、還有哪些因素會影響教學。",
  activity: "活動優先：可以先在課例寫活動，連結單元想法的重點後再回來補寫這裡。",
};

type VersionMeta = Pick<CoreVersion, "id" | "version_no" | "completed_at" | "phase">;

const cellKey = (focusKey: string, q: QuestionId) => `${focusKey}:${q}`;

/** Why the example was asked for; only the research trigger depends on it. */
type ExampleSource = "layer2" | "button" | "retype";

function exampleTrigger(q: QuestionId, source: ExampleSource) {
  if (source === "layer2") return `${q}-L2-EX`;
  if (source === "retype") return `${q}-EX-retype`;
  return `${q}-EX`;
}

export function CorePage() {
  const unitId = Number(useParams().unitId);
  const [params] = useSearchParams();
  if (params.get("changes")) return <CoreChanges key={unitId} unitId={unitId} />;
  if (params.get("revise")) return <CoreRevision key={unitId} unitId={unitId} />;
  return <CoreEditor key={unitId} unitId={unitId} />;
}

function CoreEditor({ unitId }: { unitId: number }) {
  useDocumentTitle("單元想法");
  const { aiEnabled, config, routeChoiceEnabled } = useApp();

  const [unit, setUnit] = useState<Unit | null>(null);
  const { active: activeClass } = useActiveClass(unit);
  const [questions, setQuestions] = useState<CoreQuestion[]>(FALLBACK_QUESTIONS);
  const [meta, setMeta] = useState<VersionMeta | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [focuses, setFocuses] = useState<FocusState[]>([]);
  const focusesRef = useRef<FocusState[]>([]);
  const focusTabsId = useId();
  const [activeFocusKey, setActiveFocusKey] = useState<string | null>(null);
  const addFocusRef = useRef<HTMLButtonElement>(null);
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);

  const [completing, setCompleting] = useState(false);
  const [completeMessage, setCompleteMessage] = useState<string | null>(null);
  const [completeError, setCompleteError] = useState<string | null>(null);

  const [activeHelp, setActiveHelp] = useState<{ focusKey: string; q: QuestionId } | null>(null);
  // A queued save runs with the onChange of an older render, so the open cell is read from a ref.
  const activeHelpRef = useRef(activeHelp);
  const [help, setHelp] = useState<Record<string, HelpState>>({});
  const helpRef = useRef<Record<string, HelpState>>({});
  // 「Manna 有個問題想問你」 (#286): one entry per written cell, keyed by cellKey(focusKey, q).
  const [followUps, setFollowUps] = useState<Record<string, FollowUpState>>({});
  const followUpsRef = useRef<Record<string, FollowUpState>>({});
  // The answer a cell had when the teacher entered it; a hint only follows something written now.
  const enteredWith = useRef<Record<string, string>>({});
  // Cells with an offer request still running: one offer per cell at a time.
  const offerInFlight = useRef<Set<string>>(new Set());
  // Cells left again while their offer was running: the newer answer gets a hint once it is done.
  const offerAgain = useRef<Set<string>>(new Set());
  // Bumped whenever cached examples are dropped, so a request still in flight is ignored.
  const exampleEpoch = useRef(0);
  // The unit type the cached examples were fetched under; a different type invalidates them.
  const examplesUnitType = useRef<Unit["unit_type"] | undefined>(undefined);

  useEffect(() => {
    activeHelpRef.current = activeHelp;
  }, [activeHelp]);

  // ---------- loading ----------
  useEffect(() => {
    let alive = true;
    api
      .getUnit(unitId)
      .then((u) => {
        if (!alive) return;
        setUnit(u);
        // Remember the type the cached examples are fetched under.
        if (examplesUnitType.current === undefined) examplesUnitType.current = u.unit_type ?? null;
      })
      .catch(() => undefined);
    api
      .coreQuestions()
      .then((qs) => {
        if (alive && Array.isArray(qs) && qs.length > 0) setQuestions(qs);
      })
      .catch(() => undefined);
    api
      .getCore(unitId)
      .then((version) => {
        if (!alive) return;
        const loaded = [...version.focuses].sort((a, b) => a.position - b.position).map(focusFromServer);
        const initial = loaded.length > 0 ? loaded : [emptyFocus()];
        focusesRef.current = initial;
        setFocuses(initial);
        setActiveFocusKey(initial[0]?.key ?? null);
        setMeta(version);
      })
      .catch((err: unknown) => alive && setLoadError(errorMessage(err)));
    logScaffold("SC-CORE", "show");
    return () => {
      alive = false;
    };
  }, [unitId]);

  // ---------- saving ----------
  const setFocusesSilently = useCallback((updater: (prev: FocusState[]) => FocusState[]) => {
    const next = updater(focusesRef.current);
    focusesRef.current = next;
    setFocuses(next);
  }, []);

  const { dirty, saving, error: saveError, savedAt, touch, flush } = useAutosave(async () => {
    const snapshot = focusesRef.current;
    const version = await api.saveCoreDraft(unitId, buildDraft(snapshot));
    const returned = [...(version.focuses ?? [])].sort((a, b) => a.position - b.position);
    const idByKey = new Map<string, number>();
    snapshot.forEach((focus, index) => {
      const saved = returned[index];
      if (focus.id === undefined && saved) idByKey.set(focus.key, saved.id);
    });
    if (idByKey.size > 0) {
      setFocusesSilently((prev) =>
        prev.map((focus) => (focus.id === undefined && idByKey.has(focus.key) ? { ...focus, id: idByKey.get(focus.key) } : focus)),
      );
    }
    setMeta(version);
    return new Date().toISOString();
  }, { flushOnUnmount: true });

  function saveDraft() {
    // An explicit save also creates the initial draft and allocates IDs for unsaved focus rows.
    if (!dirty) touch();
    return flush();
  }

  const edit = useCallback(
    (updater: (prev: FocusState[]) => FocusState[]) => {
      setFocusesSilently(updater);
      touch();
      setCompleteMessage(null);
    },
    [setFocusesSilently, touch],
  );

  const updateCell = useCallback(
    (focusKey: string, q: QuestionId, change: (c: CellState) => CellState) => {
      edit((prev) =>
        prev.map((f) => (f.key === focusKey ? { ...f, cells: { ...f.cells, [q]: change(f.cells[q]) } } : f)),
      );
    },
    [edit],
  );

  // ---------- focuses ----------
  function addFocus() {
    if (focusesRef.current.length >= MAX_FOCUSES) return;
    const f = emptyFocus();
    edit((prev) => [...prev, f]);
    setActiveFocusKey(f.key);
  }

  function removeFocus(key: string) {
    const remaining = focusesRef.current.filter((f) => f.key !== key);
    edit(() => remaining);
    setConfirmRemove(null);
    if (activeHelp?.focusKey === key) setActiveHelp(null);
    setActiveFocusKey(remaining[0]?.key ?? null);
  }

  // ---------- help (SC-CORE-HELP) ----------
  const setHelpFor = useCallback((key: string, change: (h: HelpState) => HelpState) => {
    const current = helpRef.current[key] ?? { entries: [], loading: false, error: null };
    const next = { ...helpRef.current, [key]: change(current) };
    helpRef.current = next;
    setHelp(next);
  }, []);

  const setFollowUp = useCallback((key: string, next: FollowUpState | null) => {
    const current = { ...followUpsRef.current };
    if (next === null) delete current[key];
    else current[key] = next;
    followUpsRef.current = current;
    setFollowUps(current);
  }, []);

  /** The teacher is typing in the answer box: the draft lives here, not in the prompt. */
  const setFollowUpDraft = useCallback(
    (key: string, text: string) => {
      const current = followUpsRef.current[key];
      if (!current) return;
      setFollowUp(key, { ...current, draft: text });
    },
    [setFollowUp],
  );

  /** The answer box took focus: the one-shot focus request is spent, so a remount will not steal it. */
  const clearFollowUpFocus = useCallback(
    (key: string) => {
      const current = followUpsRef.current[key];
      if (!current?.focusOnOpen) return;
      setFollowUp(key, { ...current, focusOnOpen: false });
    },
    [setFollowUp],
  );

  // The layer-2 example comes from the server (never AI) and is fetched on its own; a cell that
  // already has one is left alone. `source` only picks the research trigger.
  async function loadExample(focusKey: string, q: QuestionId, source: ExampleSource) {
    const key = cellKey(focusKey, q);
    const current = helpRef.current[key];
    if (current?.example || current?.exampleLoading) return;
    const epoch = exampleEpoch.current;
    setHelpFor(key, (h) => ({ ...h, exampleLoading: true, exampleError: null, exampleStale: false }));
    let focus = focusesRef.current.find((f) => f.key === focusKey);
    if (focus && focus.id === undefined) {
      await saveDraft();
      if (epoch !== exampleEpoch.current) return;
      focus = focusesRef.current.find((f) => f.key === focusKey);
    }
    try {
      // Without a saved focus id the example is still fetched, just without focus_id.
      const example = await api.coreExample(unitId, q, focus?.id);
      if (epoch !== exampleEpoch.current) return;
      setHelpFor(key, (h) => ({ ...h, exampleLoading: false, example }));
      if (example.example) logScaffold("SC-CORE-HELP", "show", { trigger: exampleTrigger(q, source) });
    } catch (err) {
      if (epoch !== exampleEpoch.current) return;
      setHelpFor(key, (h) => ({ ...h, exampleLoading: false, exampleError: errorMessage(err) }));
    }
  }

  // A new unit type invalidates every cached example: mark them all stale (and ignore any request
  // still in flight), then fetch again for the cell that is open.
  function resetExamples() {
    exampleEpoch.current += 1;
    const open = activeHelpRef.current;
    const next: Record<string, HelpState> = {};
    for (const [key, h] of Object.entries(helpRef.current)) {
      const cleared: HelpState = { ...h, exampleLoading: false, exampleError: null };
      delete cleared.example;
      // A cell that had an example, a pending fetch or a failed fetch has to be fetched again.
      if (h.example || h.exampleLoading || h.exampleError) cleared.exampleStale = true;
      next[key] = cleared;
    }
    helpRef.current = next;
    setHelp(next);
    if (open && next[cellKey(open.focusKey, open.q)]?.exampleStale) {
      void loadExample(open.focusKey, open.q, "retype");
    }
  }

  async function requestLevel(focusKey: string, q: QuestionId, level: AssistLevel) {
    const key = cellKey(focusKey, q);
    setHelpFor(key, (h) => ({ ...h, loading: true, error: null }));
    let focus = focusesRef.current.find((f) => f.key === focusKey);
    if (focus && focus.id === undefined) {
      await saveDraft();
      focus = focusesRef.current.find((f) => f.key === focusKey);
    }
    if (!focus || focus.id === undefined) {
      setHelpFor(key, (h) => ({ ...h, loading: false, error: "請先儲存草稿，再請 Manna 協助。" }));
      return;
    }
    try {
      const result = await api.coreAssist({
        unit_id: unitId,
        focus_id: focus.id,
        question_id: q,
        level,
        ...(activeClass ? { class_id: activeClass.id } : {}),
      });
      setHelpFor(key, (h) => ({
        ...h,
        loading: false,
        entries: [...h.entries, { level, result, shownAt: Date.now() }],
      }));
      if (result.status === "shown") {
        logScaffold("SC-CORE-HELP", "show", { trigger: `${q}-L${level}` });
      }
    } catch (err) {
      setHelpFor(key, (h) => ({ ...h, loading: false, error: errorMessage(err) }));
    }
  }

  function openHelp(focusKey: string, q: QuestionId) {
    setActiveHelp({ focusKey, q });
    logScaffold("SC-CORE-HELP", "expand", { trigger: `${q}-L1` });
    const existing = helpRef.current[cellKey(focusKey, q)];
    // The cached example was dropped after a unit-type change: fetch it again for this cell.
    if (existing?.exampleStale) void loadExample(focusKey, q, "retype");
    if (existing && (existing.entries.length > 0 || existing.loading)) return;
    if (!aiEnabled) return;
    void requestLevel(focusKey, q, 1);
  }

  function continueHelp(level: AssistLevel) {
    if (!activeHelp) return;
    const entries = helpRef.current[cellKey(activeHelp.focusKey, activeHelp.q)]?.entries ?? [];
    const last = entries[entries.length - 1];
    if (last?.level === level) {
      // A retry of a layer this cell already has: research must not read it as a second continue.
      logScaffold("SC-CORE-HELP", "expand", { trigger: `${activeHelp.q}-L${level}-retry` });
    } else if (level > 1) {
      logScaffold("SC-CORE-HELP", "expand", { trigger: `${activeHelp.q}-L${level}` });
    }
    // Layer 2 always asks for the example too; loadExample skips a cell that already has one.
    if (level === 2) void loadExample(activeHelp.focusKey, activeHelp.q, "layer2");
    void requestLevel(activeHelp.focusKey, activeHelp.q, level);
  }

  async function sendHelpDecision(key: string, index: number, decision: "answer" | "skip", thumbs?: Thumbs) {
    const entry = helpRef.current[key]?.entries[index];
    if (!entry || entry.result.interaction_id === null) return;
    try {
      await api.sendDecision(entry.result.interaction_id, {
        decision,
        ...(thumbs ? { thumbs } : {}),
      });
      setHelpFor(key, (h) => ({
        ...h,
        entries: h.entries.map((e, i) => (i === index ? { ...e, decisionError: null } : e)),
      }));
    } catch (err) {
      setHelpFor(key, (h) => ({
        ...h,
        entries: h.entries.map((e, i) => (i === index ? { ...e, decisionError: errorMessage(err) } : e)),
      }));
    }
  }

  function onHelpDecision(index: number, decision: "answer" | "skip") {
    if (!activeHelp) return;
    const key = cellKey(activeHelp.focusKey, activeHelp.q);
    const entry = helpRef.current[key]?.entries[index];
    if (!entry) return;
    setHelpFor(key, (h) => ({
      ...h,
      entries: h.entries.map((e, i) => (i === index ? { ...e, decision } : e)),
    }));
    void sendHelpDecision(key, index, decision, entry.thumbs);
    logScaffold("SC-CORE-HELP", decision === "answer" ? "use" : "skip", {
      trigger: `${activeHelp.q}-L${entry.level}`,
      dwell_ms: Math.max(0, Date.now() - entry.shownAt),
    });
    if (decision === "answer") {
      const textarea = document.getElementById(`${activeHelp.focusKey}-${activeHelp.q}-answer`);
      if (textarea instanceof HTMLTextAreaElement && !textarea.disabled) textarea.focus();
    }
  }

  function onHelpThumbs(index: number, thumbs: Thumbs) {
    if (!activeHelp) return;
    const key = cellKey(activeHelp.focusKey, activeHelp.q);
    const entry = helpRef.current[key]?.entries[index];
    if (!entry) return;
    const nextThumbs = entry.thumbs === thumbs ? undefined : thumbs;
    setHelpFor(key, (h) => ({
      ...h,
      entries: h.entries.map((e, i) => (i === index ? { ...e, thumbs: nextThumbs } : e)),
    }));
    // A decision already sent gets the rating attached; otherwise it goes with 回答／略過.
    if (entry.decision && nextThumbs) void sendHelpDecision(key, index, entry.decision, nextThumbs);
  }

  // ---------- 「Manna 有個問題想問你」 (#286) ----------
  /** Leaving a written cell saves the draft, then offers the hint. A failed offer is never shown. */
  async function offerFollowUp(focusKey: string, q: QuestionId) {
    // aiEnabled is true until /api/config lands: only offer once the server has answered.
    if (config === null || !aiEnabled) return;
    const key = cellKey(focusKey, q);
    const cell = focusesRef.current.find((f) => f.key === focusKey)?.cells[q];
    if (!cell || cell.noIdea || !cell.answer.trim()) return;
    // Nothing written in this visit: the teacher only moved through the cell.
    if (cell.answer === enteredWith.current[key]) return;
    const current = followUpsRef.current[key];
    if (current?.phase === "asking" || current?.phase === "open") return;
    // One offer per cell at a time: a second blur while the first is running waits behind it.
    if (offerInFlight.current.has(key)) {
      offerAgain.current.add(key);
      return;
    }
    offerInFlight.current.add(key);
    try {
      const failed = await flush();
      if (failed) return;
      // The cell may have changed while the draft was saving: only the answer just saved counts.
      const now = focusesRef.current.find((f) => f.key === focusKey)?.cells[q];
      if (!now || now.noIdea || !now.answer.trim() || now.answer !== cell.answer) return;
      // Only a saved answer counts as written, so leaving again after a failed save retries.
      enteredWith.current[key] = cell.answer;
      const focus = focusesRef.current.find((f) => f.key === focusKey);
      if (!focus || focus.id === undefined) return;
      const followUp = await api.offerFollowUp(unitId, { focus_id: focus.id, question_id: q });
      if (followUp.answered_at || followUp.dismissed_at) {
        setFollowUp(key, null);
        return;
      }
      setFollowUp(key, {
        followUp,
        answer: cell.answer,
        phase: followUp.opened_at && followUp.question ? "open" : "hint",
        question: followUp.question,
        draft: "",
        focusOnOpen: false,
        error: null,
        busy: false,
      });
    } catch {
      // A hint is never an error for the teacher: the offer simply does not show.
    } finally {
      offerInFlight.current.delete(key);
      // The teacher left again while this offer was saving: offer for the answer written since.
      if (offerAgain.current.delete(key)) void offerFollowUp(focusKey, q);
    }
  }

  /** The hint was clicked: ask Manna for one question, then open the follow-up with it. The follow-up
   * is opened either way — with a null interaction when Manna had no question — so the click is recorded. */
  async function askFollowUp(focusKey: string, q: QuestionId) {
    const key = cellKey(focusKey, q);
    const current = followUpsRef.current[key];
    if (!current) return;
    setFollowUp(key, { ...current, phase: "asking", error: null });
    // 「不用了」 removes the state or moves the phase on: only this ask may still continue.
    const stillAsking = () => {
      const now = followUpsRef.current[key];
      return now !== undefined && now.followUp.id === current.followUp.id && now.phase === "asking";
    };
    let shown: AiResult<CoreAssistOutput> | null = null;
    let assistError: string | null = null;
    let message: string | null = null;
    try {
      const result = await api.coreAssist({
        unit_id: unitId,
        focus_id: current.followUp.focus_id,
        question_id: q,
        level: 3,
        ...(activeClass ? { class_id: activeClass.id } : {}),
      });
      message = result.message;
      if (result.status === "shown" && result.output) shown = result;
    } catch (err) {
      assistError = errorMessage(err);
    }
    // Dismissed while Manna was thinking: stop here, without opening or writing anything back.
    if (!stillAsking()) return;
    let openError: string | null = null;
    let opened: FollowUpState["followUp"] = current.followUp;
    try {
      // Research needs to know the teacher clicked even when no question came back.
      opened = await api.openFollowUp(current.followUp.id, {
        ai_interaction_id: shown ? shown.interaction_id : null,
      });
    } catch (err) {
      // 409 means the follow-up was dismissed elsewhere: drop the hint so the next click does not ask Manna again.
      if (err instanceof ApiError && err.status === 409 && stillAsking()) {
        setFollowUp(key, null);
        return;
      }
      openError = errorMessage(err);
    }
    // Dismissed while the open request was in flight: the API refused it, so nothing is written back.
    if (!stillAsking()) return;
    if (shown && !openError) {
      setFollowUp(key, {
        ...current,
        followUp: opened,
        phase: "open",
        question: shown.output?.text ?? null,
        // Only this click earns the focus: a question that arrives later never steals it.
        focusOnOpen: true,
        error: null,
        busy: false,
      });
      return;
    }
    setFollowUp(key, {
      ...current,
      followUp: opened,
      phase: "hint",
      question: null,
      focusOnOpen: false,
      error: openError ?? assistError ?? message ?? "Manna 這次沒有想出問題，可以再按一次。",
      busy: false,
    });
  }

  async function answerFollowUp(key: string, text: string) {
    const current = followUpsRef.current[key];
    if (!current) return;
    setFollowUp(key, { ...current, busy: true, error: null });
    try {
      const followUp = await api.answerFollowUp(current.followUp.id, text);
      setFollowUp(key, {
        ...current,
        followUp,
        phase: "answered",
        question: current.question,
        error: null,
        busy: false,
      });
    } catch (err) {
      setFollowUp(key, { ...current, phase: "open", error: errorMessage(err), busy: false });
    }
  }

  function dismissFollowUp(key: string) {
    const current = followUpsRef.current[key];
    setFollowUp(key, null);
    if (!current) return;
    void api.dismissFollowUp(current.followUp.id).catch(() => undefined);
  }

  // ---------- complete ----------
  async function complete() {
    setCompleting(true);
    setCompleteError(null);
    setCompleteMessage(null);
    const failed = await saveDraft();
    if (failed !== null) {
      setCompleting(false);
      setCompleteError("草稿尚未儲存成功，請稍後再按一次「完成單元想法」。");
      return;
    }
    try {
      const version = await api.completeCore(unitId);
      setMeta(version);
      setCompleteMessage(
        `已完成單元想法${version.completed_at ? `（${dateTime(version.completed_at)}）` : ""}。之後仍可回來修改。`,
      );
    } catch (err) {
      setCompleteError(errorMessage(err));
    } finally {
      setCompleting(false);
    }
  }

  // ---------- render ----------
  if (loadError) return <ErrorText message={loadError} />;
  if (!meta) return <Loading />;

  const route = effectiveRoute(routeChoiceEnabled, unit?.prep_route);
  const highlights = unit ? ROUTE_CORE_HIGHLIGHTS[route] : [];
  const activeFocusIndex = focuses.findIndex((f) => f.key === activeFocusKey);
  const activeFocus = activeFocusIndex >= 0 ? focuses[activeFocusIndex] : undefined;
  const helpFocusIndex = activeHelp ? focuses.findIndex((f) => f.key === activeHelp.focusKey) : -1;
  const helpQuestion = activeHelp ? (questions.find((q) => q.id === activeHelp.q) ?? null) : null;

  let saveLabel = "";
  if (saving) saveLabel = "儲存中…";
  else if (dirty) saveLabel = "有尚未儲存的變更（會自動儲存）";
  else if (savedAt) saveLabel = `已儲存 ${clock(savedAt)}`;

  return (
    <section aria-labelledby="core-heading">
      <p className="crumbs">
        {activeClass ? (
          <>
            <Link to="/classes">班級</Link> / <Link to={`/classes/${activeClass.id}`}>{activeClass.name}</Link>
          </>
        ) : (
          <>
            <Link to="/classes">班級</Link> / <Link to="/units">備課庫</Link>
          </>
        )}{" "}
        / <Link to={`/units/${unitId}`}>{unit?.title ?? "單元"}</Link> / 單元想法
      </p>
      <div className="page-head">
        <h1 id="core-heading">
          單元想法 <small className="en">CoRe</small>
        </h1>
        <p className="core-pre-question">{CORE_PRE_QUESTION}</p>
        <p className="quiet-note">
          八題都可以留白，想到再寫；會自動儲存。
          {meta.completed_at ? `已在 ${dateTime(meta.completed_at)} 標為寫好。` : ""}
        </p>
      </div>

      {unit && (
        <UnitTypePicker
          value={unit.unit_type ?? null}
          onChange={async (type) => {
            const updated = await api.updateUnit(unitId, { unit_type: type });
            setUnit(updated);
          }}
          onSaved={(type) => {
            // Only a real change invalidates the cached examples; reset once, after the saves.
            if (examplesUnitType.current === type) return;
            resetExamples();
            examplesUnitType.current = type;
          }}
        />
      )}

      {meta.completed_at && meta.phase === "pre" && <RevisionEntry unitId={unitId} />}

      {unit && (
        <Notice>
          {routeChoiceEnabled ? <strong>{PREP_ROUTE_LABELS[route]}：</strong> : null}
          {ROUTE_CORE_NOTES[route]}
        </Notice>
      )}

      <div className="core-layout">
        <div className="core-main">
          <div className="focus-tabs">
            {focuses.length > 0 && (
              <Tabs
                label="可以遷移到新情境的重要概念"
                tabs={focuses.map((focus, index) => {
                  const idea = focus.big_idea.trim();
                  const summary = idea ? `：${idea.slice(0, 12)}${idea.length > 12 ? "…" : ""}` : "";
                  return [focus.key, `重要概念 ${index + 1}${summary}`];
                })}
                current={activeFocusKey}
                idPrefix={focusTabsId}
                className="focus-tab-list"
                tabClassName="focus-tab"
                selectedClassName="is-selected"
                onChange={setActiveFocusKey}
              />
            )}
            <button
              type="button"
              ref={addFocusRef}
              className="ghost-button add-focus"
              onClick={addFocus}
              disabled={focuses.length >= MAX_FOCUSES}
            >
              ＋ 新增重要概念
            </button>
          </div>

          {focuses.length === 0 && (
            <p className="empty-preview">目前還沒有重要概念。可以按「新增重要概念」，或直接完成（允許留白）。</p>
          )}

          {activeFocus && (
            <div
              id={`${focusTabsId}-panel-${activeFocus.key}`}
              className="panel-card focus-card"
              role="tabpanel"
              aria-label={`重要概念 ${activeFocusIndex + 1} 的八題`}
            >
              <div className="card-heading">
                <label className="field-label focus-label" htmlFor={`${activeFocus.key}-big-idea`}>
                  可以遷移到新情境的重要概念 {activeFocusIndex + 1}
                </label>
                <InlineConfirm
                  variant="ghost"
                  triggerLabel="移除此概念"
                  groupLabel="確認移除重要概念"
                  confirmLabel="確定移除"
                  question="確定移除這個概念？"
                  open={confirmRemove === activeFocus.key}
                  onOpenChange={(open) => setConfirmRemove(open ? activeFocus.key : null)}
                  onConfirm={() => removeFocus(activeFocus.key)}
                  focusAfterConfirm={() => addFocusRef.current}
                />
              </div>
              <textarea
                id={`${activeFocus.key}-big-idea`}
                rows={2}
                value={activeFocus.big_idea}
                placeholder="例如：用具體的事件和行動說明一個人的特質，比只堆形容詞更有說服力。"
                onChange={(e) => {
                  const value = e.target.value;
                  edit((prev) => prev.map((f) => (f.key === activeFocus.key ? { ...f, big_idea: value } : f)));
                }}
              />
              <PrivacyHint />

              <div className="core-cells">
                {questions.map((question) => {
                  const key = cellKey(activeFocus.key, question.id);
                  const cellId = `${activeFocus.key}-${question.id}`;
                  const cell = activeFocus.cells[question.id];
                  const followUp = followUps[key];
                  // A hint for an older answer is hidden; an open question stays until it is answered.
                  const showFollowUp =
                    aiEnabled &&
                    followUp !== undefined &&
                    (followUp.phase !== "hint" || cell.answer === followUp.answer);
                  return (
                    // Keyed by cellId: switching 重要概念 unmounts the cells, so a waiting leave is cleaned up.
                    <CoreCell
                      key={cellId}
                      question={question}
                      cellId={cellId}
                      cell={cell}
                      isHelpActive={activeHelp?.focusKey === activeFocus.key && activeHelp.q === question.id}
                      highlighted={highlights.includes(question.id)}
                      onAnswer={(value) => updateCell(activeFocus.key, question.id, (c) => ({ ...c, answer: value }))}
                      onToggleNoIdea={(on) =>
                        updateCell(activeFocus.key, question.id, (c) =>
                          on
                            ? { ...c, noIdea: true, stash: c.answer, answer: "" }
                            : { ...c, noIdea: false, answer: c.stash, stash: "" },
                        )
                      }
                      onEnter={() => {
                        enteredWith.current[key] = cell.answer;
                      }}
                      onLeave={() => void offerFollowUp(activeFocus.key, question.id)}
                      onHelp={() => openHelp(activeFocus.key, question.id)}
                    >
                      {/* Only the hint is announced; the prompt has its own status texts. */}
                      <p className="sr-only" aria-live="polite">
                        {followUp && showFollowUp && followUp.phase === "hint" ? "Manna 有個問題想問你" : ""}
                      </p>
                      {followUp && showFollowUp ? (
                        <FollowUpPrompt
                          key={followUp.followUp.id}
                          state={followUp}
                          cellId={cellId}
                          onAsk={() => void askFollowUp(activeFocus.key, question.id)}
                          onDraft={(text) => setFollowUpDraft(key, text)}
                          onAnswer={(text) => void answerFollowUp(key, text)}
                          onDismiss={() => dismissFollowUp(key)}
                          onFocused={() => clearFollowUpFocus(key)}
                        />
                      ) : null}
                    </CoreCell>
                  );
                })}
              </div>
            </div>
          )}

          <div className="core-actions panel-card">
            <div className="save-state" aria-live="polite">
              {saveLabel}
              <ErrorText message={saveError ? `草稿儲存失敗：${saveError}` : null} />
            </div>
            <div className="button-row">
              <button type="button" className="secondary-button" onClick={() => void saveDraft()}>
                儲存草稿
              </button>
              <button type="button" className="primary-button" onClick={() => void complete()} disabled={completing}>
                {completing ? "處理中…" : "完成單元想法"}
              </button>
            </div>
            {completeMessage && <Notice tone="success">{completeMessage}</Notice>}
            <ErrorText message={completeError} />
            <p className="field-hint">留白或選「目前沒有想法」都可以完成；完成後仍可回來修改。</p>
            <p className="core-next">
              <Link to={`/units/${unitId}`}>
                {route === "activity" ? "下一步：回到單元頁繼續寫課例" : "下一步：到單元頁建立或打開課例"}
              </Link>
            </p>
          </div>
        </div>

        <HelpPanel
          key={activeHelp ? cellKey(activeHelp.focusKey, activeHelp.q) : "idle"}
          question={helpQuestion}
          focusLabel={helpFocusIndex >= 0 ? `可以遷移到新情境的重要概念 ${helpFocusIndex + 1}` : ""}
          help={activeHelp ? help[cellKey(activeHelp.focusKey, activeHelp.q)] : undefined}
          aiEnabled={aiEnabled}
          onContinue={continueHelp}
          onDecision={onHelpDecision}
          onThumbs={onHelpThumbs}
          onClose={() => setActiveHelp(null)}
          onShowExample={() => {
            if (!activeHelp) return;
            logScaffold("SC-CORE-HELP", "expand", { trigger: `${activeHelp.q}-EX` });
            void loadExample(activeHelp.focusKey, activeHelp.q, "button");
          }}
        />
      </div>
    </section>
  );
}
