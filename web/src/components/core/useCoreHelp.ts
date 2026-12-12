import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { api, errorMessage } from "../../api/client";
import type { AssistLevel, QuestionId, Thumbs, Unit } from "../../api/types";
import type { HelpState } from "./HelpPanel";
import type { FocusState } from "../../lib/core";
import { logScaffold } from "../../lib/scaffold";
import type { ActiveClass } from "../../context/useActiveClass";

export const cellKey = (focusKey: string, q: QuestionId) => `${focusKey}:${q}`;

/** Why the example was asked for; only the research trigger depends on it. */
type ExampleSource = "layer2" | "button" | "retype";

function exampleTrigger(q: QuestionId, source: ExampleSource) {
  if (source === "layer2") return `${q}-L2-EX`;
  if (source === "retype") return `${q}-EX-retype`;
  return `${q}-EX`;
}

/**
 * 單元想法's help and examples (SC-CORE-HELP, #396): which cell's help is open, each cell's layers
 * of Manna's help and its server example, and what opens, continues, rates and closes them. The
 * examples are dropped when the unit type changes (`resetExamples`). The follow-up question
 * (「Manna 有個問題想問你」) stays with the page.
 */
export function useCoreHelp({
  unitId,
  aiEnabled,
  activeClass,
  focusesRef,
  saveDraft,
}: {
  unitId: number;
  aiEnabled: boolean;
  activeClass: ActiveClass["active"];
  /** The focus rows as last edited: a row without an id is saved before Manna is asked. */
  focusesRef: RefObject<FocusState[]>;
  /** Saves the draft, giving new focus rows their ids. */
  saveDraft: () => Promise<unknown>;
}) {
  const [activeHelp, setActiveHelp] = useState<{ focusKey: string; q: QuestionId } | null>(null);
  // A queued save runs with the onChange of an older render, so the open cell is read from a ref.
  const activeHelpRef = useRef(activeHelp);
  const [help, setHelp] = useState<Record<string, HelpState>>({});
  const helpRef = useRef<Record<string, HelpState>>({});
  // Bumped whenever cached examples are dropped, so a request still in flight is ignored.
  const exampleEpoch = useRef(0);
  // The unit type the cached examples were fetched under; a different type invalidates them.
  const examplesUnitType = useRef<Unit["unit_type"] | undefined>(undefined);

  useEffect(() => {
    activeHelpRef.current = activeHelp;
  }, [activeHelp]);

  const setHelpFor = useCallback((key: string, change: (h: HelpState) => HelpState) => {
    const current = helpRef.current[key] ?? { entries: [], loading: false, error: null };
    const next = { ...helpRef.current, [key]: change(current) };
    helpRef.current = next;
    setHelp(next);
  }, []);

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

  /** The unit loaded: remember the type the cached examples are fetched under (the first time only). */
  const rememberUnitType = useCallback((type: Unit["unit_type"]) => {
    if (examplesUnitType.current === undefined) examplesUnitType.current = type;
  }, []);

  /** The unit type was saved: only a real change invalidates the cached examples; reset once, after the saves. */
  function unitTypeSaved(type: Unit["unit_type"]) {
    if (examplesUnitType.current === type) return;
    resetExamples();
    examplesUnitType.current = type;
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

  return {
    activeHelp,
    setActiveHelp,
    help,
    rememberUnitType,
    unitTypeSaved,
    loadExample,
    openHelp,
    continueHelp,
    onHelpDecision,
    onHelpThumbs,
  };
}
