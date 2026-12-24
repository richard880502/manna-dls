import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type {
  DecisionKind,
  SopAnalysisSuggestion,
  SopContent,
  SopExitSuggestion,
  SopGoalsSuggestion,
  SopJob,
  SopJobKind,
  SopMaterial,
  SopObjectivesSuggestion,
  SopRedoRequest,
  ScaffoldCode,
  SopTasksSuggestion,
  SopWarmupSuggestion,
  WorksheetSettings,
  MaterialExam,
} from "../../api/types";
import { logScaffold } from "../../lib/scaffold";
import { emptyContent, normalizeContent } from "../../lib/sop";
import { useAutosave } from "../../lib/useAutosave";

/** How often a running AI job is asked for. Tests shorten it. */
export const sopConfig = { pollMs: 2000 };

export interface MaterialDraft {
  title: string;
  source_note: string;
  text: string;
}

export interface SopJobs {
  analysis: SopJob<SopAnalysisSuggestion> | null;
  objectives: SopJob<SopObjectivesSuggestion> | null;
  goals: SopJob<SopGoalsSuggestion> | null;
  tasks: SopJob<SopTasksSuggestion> | null;
  warmup: SopJob<SopWarmupSuggestion> | null;
  exit_ticket: SopJob<SopExitSuggestion> | null;
  /** 換一個、這一段再建議一次：上次整批之後的單項重做，舊到新 */
  redo: SopJob[];
}

const KINDS: SopJobKind[] = ["analysis", "objectives", "goals", "tasks", "warmup", "exit_ticket"];

const noJobError = (): Record<SopJobKind, string | null> => ({
  analysis: null,
  objectives: null,
  goals: null,
  tasks: null,
  warmup: null,
  exit_ticket: null,
});

const emptyJobs = (): SopJobs => ({
  analysis: null,
  objectives: null,
  goals: null,
  tasks: null,
  warmup: null,
  exit_ticket: null,
  redo: [],
});

/** The newest redo job of a stage for one suggestion (slot), if any. */
function redoFor(jobs: SopJobs, kind: SopJobKind, parentJobId: number | null | undefined, slot: string) {
  return (
    [...jobs.redo]
      .reverse()
      .find((j) => j.kind === kind && j.slot === slot && (parentJobId == null || j.parent_job_id === parentJobId)) ??
    null
  );
}

/** What one paragraph of 逐段分析 or 逐段整合目標 shows: a running redo, or a suggestion. */
export type ParagraphOffer<E> = { kind: "pending"; job: SopJob } | { kind: "entry"; job: SopJob; entry: E };

/**
 * The suggestion a paragraph shows now: the newest of the whole run and of the paragraph's own redo,
 * as long as the teacher has not decided on it.
 */
export function paragraphOffer<E extends { paragraph_id: string; paragraph_no: number }>(
  jobs: SopJobs,
  kind: "analysis" | "goals",
  whole: SopJob<{ paragraphs: E[] }> | null,
  paragraphId: string,
): ParagraphOffer<E> | null {
  const redo = redoFor(jobs, kind, null, `p:${paragraphId}`) as SopJob<{ paragraphs: E[] }> | null;
  const source = redo && (!whole || redo.id > whole.id) ? redo : whole;
  if (!source) return null;
  if (source.status === "running" || source.result?.status !== "shown") {
    return source === redo ? { kind: "pending", job: source } : null;
  }
  const entry = source.result.output?.paragraphs.find((g) => g.paragraph_id === paragraphId);
  if (!entry) return null;
  if (source.decided.includes(entry.paragraph_no)) return null;
  return { kind: "entry", job: source, entry };
}

/** Where a suggestion of a stage stands now: the whole run's, or the newest 換一個 that was shown. */
export interface RedoChain<T> {
  /** The job the visible suggestion comes from. */
  job: SopJob<T>;
  /** `item_index` of the suggestion inside that job (the index a decision is logged with). */
  index: number;
  /** A 換一個 that is running or did not work (or ended `blocked`): shown instead of the suggestion. */
  pending: SopJob | null;
}

/**
 * Follows 換一個 from one suggestion of the whole run: a redo of a redo uses the redo job as its
 * parent. `after`: the index a suggestion has inside a redo job (0, or 100 for the word group).
 */
export function followRedo<T>(
  jobs: SopJobs,
  kind: SopJobKind,
  whole: SopJob<T>,
  home: number,
  after = 0,
): RedoChain<T> {
  let job = whole;
  let index = home;
  for (;;) {
    const next = redoFor(jobs, kind, job.id, `${job.id}:${index}`) as SopJob<T> | null;
    if (!next) return { job, index, pending: null };
    if (next.status !== "done" || next.result?.status !== "shown") return { job, index, pending: next };
    job = next;
    index = after;
  }
}

type StageOutput<K extends SopJobKind> = NonNullable<SopJobs[K]> extends SopJob<infer T> ? T : never;

/** Read the visible offers and log decisions against the run that actually produced them. */
export function stageOffers<K extends SopJobKind, Slot = never>(
  sop: SopController,
  kind: K,
  resolve?: (job: SopJob<StageOutput<K>>, suggestion: StageOutput<K>) => readonly Slot[],
) {
  const job = sop.jobs[kind] as SopJob<StageOutput<K>> | null;
  const suggestion = job?.status === "done" && job.result?.status === "shown" ? job.result.output ?? null : null;
  const slots = job && suggestion && resolve ? resolve(job, suggestion) : [];
  const jobIdOf = (source: { id: number }) => source.id === job?.id ? undefined : source.id;

  function decideOn(index: number, decision: DecisionKind, source: { id: number }, revisedContent?: string) {
    sop.decide(kind, index, decision, revisedContent, jobIdOf(source));
  }

  function dismiss(index: number, source: { id: number }) {
    decideOn(index, "reject", source);
  }

  function swap(index: number, source: { id: number }) {
    dismiss(index, source);
    void sop.startJob(kind, { parent_job_id: source.id, item_index: index });
  }

  return { job, suggestion, slots, jobIdOf, decideOn, dismiss, swap };
}

/** 再試一次 after a 換一個 that did not work: the same request again. */
export function retryRedo(sop: SopController, kind: SopJobKind, failed: SopJob | null) {
  if (failed?.parent_job_id == null) return;
  void sop.startJob(kind, {
    parent_job_id: failed.parent_job_id,
    item_index: Number((failed.slot ?? "").split(":")[1] ?? 0),
  });
}

export interface SopController {
  status: "loading" | "ready" | "error";
  loadError: string | null;
  reload: () => void;
  /** Asks for one job again at once (after its queued run was cancelled) and puts the answer in `jobs`. */
  refreshJob: (id: number) => Promise<void>;
  /** The material as the server stored and split it (null: none yet). */
  material: SopMaterial | null;
  /** The lesson had a material and the teacher deleted it from the library (「教材已刪除」). */
  materialDeleted: boolean;
  /** The material is a platform exam paper: its 大題 and 參考資料 (null: it is not one). */
  materialExam: MaterialExam | null;
  /**
   * Uses a material of the teacher's library for this lesson, or (null) takes the material off
   * the lesson. Saves what is pending first. Resolves to an error message, or null.
   */
  pickMaterial: (materialId: number | null) => Promise<string | null>;
  /** What the teacher is typing in step 1. */
  draft: MaterialDraft;
  setDraft: (patch: Partial<MaterialDraft>) => void;
  content: SopContent;
  /** Every edit of the document goes through here; it is saved a moment later. */
  update: (change: (content: SopContent) => SopContent) => void;
  jobs: SopJobs;
  /** Why a job could not be started (not why it failed: that is in its result). */
  jobError: Record<SopJobKind, string | null>;
  /** `redo`: 換一個 / 這一段再建議一次 (one suggestion again; the job lands in `jobs.redo`). */
  startJob: (kind: SopJobKind, redo?: SopRedoRequest) => Promise<void>;
  /**
   * Records the teacher's decision on one suggestion and takes it off the screen. `jobId`: the
   * job the suggestion came from when it is not the stage's whole run (a redo job).
   */
  decide: (
    kind: SopJobKind,
    itemIndex: number,
    decision: DecisionKind,
    revisedContent?: string,
    jobId?: number,
  ) => void;
  /** What a worksheet made from this lesson starts with (the server's, kept current by each save). */
  worksheetSettings: WorksheetSettings | null;
  /** What the SOP's content alone suggests: the generator's ✦. */
  worksheetSuggested: WorksheetSettings | null;
  dirty: boolean;
  saving: boolean;
  saveError: string | null;
  savedAt: string | null;
  /** Saves whatever is pending (material first). Resolves to an error message, or null. */
  flush: () => Promise<string | null>;
}

const SCAFFOLD: Record<SopJobKind, ScaffoldCode> = {
  analysis: "SC-SOP-ANALYSIS",
  objectives: "SC-SOP-OBJECTIVES",
  goals: "SC-SOP-GOALS",
  tasks: "SC-SOP-TASKS",
  warmup: "SC-SOP-WARMUP",
  exit_ticket: "SC-SOP-EXIT",
};

/**
 * The lesson SOP of one lesson: loading, quiet saving, and the two AI jobs. Mount it once per
 * lesson (the page is keyed by the lesson id): it does not reset itself for another lesson.
 */
export function useSop(lessonId: number, classId: number | null): SopController {
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadSeq, setLoadSeq] = useState(0);
  const [material, setMaterial] = useState<SopMaterial | null>(null);
  const [materialDeleted, setMaterialDeleted] = useState(false);
  const [materialExam, setMaterialExam] = useState<MaterialExam | null>(null);
  const materialIdRef = useRef<number | null>(null);
  const [draft, setDraftState] = useState<MaterialDraft>({ title: "", source_note: "", text: "" });
  const [content, setContent] = useState<SopContent>(emptyContent);
  const [jobs, setJobs] = useState<SopJobs>(emptyJobs);
  // Keep asynchronous job operations ordered even before React commits a render.
  const jobsRef = useRef(jobs);
  const updateJobs = useCallback((change: (current: SopJobs) => SopJobs) => {
    const next = change(jobsRef.current);
    jobsRef.current = next;
    setJobs(next);
  }, []);
  const pollsInFlight = useRef(new Set<number>());
  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);
  const [jobError, setJobError] = useState<Record<SopJobKind, string | null>>(noJobError);
  const [worksheetSettings, setWorksheetSettings] = useState<WorksheetSettings | null>(null);
  const [worksheetSuggested, setWorksheetSuggested] = useState<WorksheetSettings | null>(null);

  const contentRef = useRef(content);
  const draftRef = useRef(draft);

  useEffect(() => {
    let alive = true;
    api
      .getSop(lessonId)
      .then((state) => {
        if (!alive) return;
        const loaded = normalizeContent(state.content);
        const loadedDraft = {
          title: state.material?.title ?? "",
          source_note: state.material?.source_note ?? "",
          text: state.material?.text ?? "",
        };
        contentRef.current = loaded;
        draftRef.current = loadedDraft;
        setContent(loaded);
        setDraftState(loadedDraft);
        setMaterial(state.material ?? null);
        setMaterialDeleted(state.material_deleted ?? false);
        setMaterialExam(state.material_exam ?? null);
        materialIdRef.current = state.material?.id ?? null;
        updateJobs(() => ({
          analysis: state.jobs?.analysis ?? null,
          objectives: state.jobs?.objectives ?? null,
          goals: state.jobs?.goals ?? null,
          tasks: state.jobs?.tasks ?? null,
          warmup: state.jobs?.warmup ?? null,
          exit_ticket: state.jobs?.exit_ticket ?? null,
          redo: state.jobs?.redo ?? [],
        }));
        setWorksheetSettings(state.worksheet_settings ?? null);
        setWorksheetSuggested(state.worksheet_suggested ?? null);
        setLoadError(null);
        setStatus("ready");
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setLoadError(errorMessage(err));
        setStatus("error");
      });
    return () => {
      alive = false;
    };
  }, [lessonId, loadSeq, updateJobs]);

  const saveContent = useCallback(async () => {
    const saved = await api.saveSop(lessonId, contentRef.current);
    if (saved.worksheet_settings) setWorksheetSettings(saved.worksheet_settings);
    if (saved.worksheet_suggested) setWorksheetSuggested(saved.worksheet_suggested);
    return saved.saved_at;
  }, [lessonId]);
  const saveMaterial = useCallback(async () => {
    const state = await api.saveSopMaterial(lessonId, draftRef.current);
    // The server split the text: its paragraphs (and their ids) are what the other steps use.
    setMaterial(state.material ?? null);
    setMaterialDeleted(state.material_deleted ?? false);
    setMaterialExam(state.material_exam ?? null);
    const nextId = state.material?.id ?? null;
    if (nextId !== materialIdRef.current) {
      // Another material: the server set the references to the old one's paragraphs aside.
      materialIdRef.current = nextId;
      const moved = normalizeContent(state.content);
      contentRef.current = moved;
      setContent(moved);
    }
    return state.saved_at;
  }, [lessonId]);
  const contentSave = useAutosave(saveContent);
  const materialSave = useAutosave(saveMaterial);

  const touchContent = contentSave.touch;
  const update = useCallback(
    (change: (content: SopContent) => SopContent) => {
      const next = change(contentRef.current);
      contentRef.current = next;
      setContent(next);
      touchContent();
    },
    [touchContent],
  );

  const touchMaterial = materialSave.touch;
  const setDraft = useCallback(
    (patch: Partial<MaterialDraft>) => {
      const next = { ...draftRef.current, ...patch };
      draftRef.current = next;
      setDraftState(next);
      touchMaterial();
    },
    [touchMaterial],
  );

  const flushMaterial = materialSave.flush;
  const flushContent = contentSave.flush;
  const flush = useCallback(async () => {
    const failed = await flushMaterial();
    if (failed) return failed;
    return flushContent();
  }, [flushMaterial, flushContent]);

  const pickMaterial = useCallback(
    async (materialId: number | null) => {
      // What is being typed belongs to the current material: save it before switching.
      const failed = await flush();
      if (failed) return `還沒有存好，所以還沒有換教材：${failed}`;
      try {
        const state = await api.saveSopMaterial(lessonId, { material_id: materialId });
        const next = state.material ?? null;
        const nextDraft = { title: next?.title ?? "", source_note: next?.source_note ?? "", text: next?.text ?? "" };
        draftRef.current = nextDraft;
        setDraftState(nextDraft);
        setMaterial(next);
        setMaterialDeleted(state.material_deleted ?? false);
        setMaterialExam(state.material_exam ?? null);
        materialIdRef.current = next?.id ?? null;
        // Paragraph references of the previous material were set aside by the server.
        const moved = normalizeContent(state.content);
        contentRef.current = moved;
        setContent(moved);
        return null;
      } catch (err) {
        return errorMessage(err);
      }
    },
    [flush, lessonId],
  );

  // Poll the jobs that are still running; the teacher is free to work on other steps meanwhile.
  const runningIds = [
    ...KINDS.map((k) => (jobs[k]?.status === "running" ? (jobs[k] as SopJob).id : null)),
    ...jobs.redo.map((j) => (j.status === "running" ? j.id : null)),
  ]
    .filter((id): id is number => id !== null)
    .join(",");
  useEffect(() => {
    const ids = runningIds === "" ? [] : runningIds.split(",").map(Number);
    if (ids.length === 0) return;
    // Each SOP job owns its own in-flight guard so a slow job cannot block the others.
    const timer = setInterval(() => {
      for (const id of ids) {
        if (pollsInFlight.current.has(id)) continue;
        const current = [...KINDS.map((kind) => jobsRef.current[kind]), ...jobsRef.current.redo]
          .find((job) => job?.id === id && job.status === "running");
        if (!current) continue;
        pollsInFlight.current.add(id);
        void api.getSopJob(id).then((job) => {
          if (!mounted.current || job.id !== id || job.kind !== current.kind || (job.slot || "") !== (current.slot || "")) return;
          const latest = job.slot
            ? jobsRef.current.redo.find((candidate) => candidate.id === id)
            : jobsRef.current[job.kind];
          // A replacement, reload, or completed job makes this response obsolete.
          if (latest !== current || latest.status !== "running") return;
          updateJobs((prev) => job.slot
            ? { ...prev, redo: prev.redo.map((candidate) => candidate.id === id ? job : candidate) }
            : { ...prev, [job.kind]: job });
          if (job.status === "done" && job.result?.status === "shown") {
            logScaffold(SCAFFOLD[job.kind], "show", { trigger: job.slot ? "redo" : "suggestions" });
          }
        }).catch(() => undefined).finally(() => {
          pollsInFlight.current.delete(id);
        });
      }
    }, sopConfig.pollMs);
    return () => clearInterval(timer);
  }, [runningIds, updateJobs]);

  const startJob = useCallback(
    async (kind: SopJobKind, redo?: SopRedoRequest) => {
      setJobError((prev) => ({ ...prev, [kind]: null }));
      logScaffold(SCAFFOLD[kind], "expand", { trigger: redo ? "redo" : "request" });
      // The job reads what is saved: save what is pending first.
      const failed = await flush();
      if (failed) {
        setJobError((prev) => ({ ...prev, [kind]: `還沒有存好，所以還沒有請 Manna：${failed}` }));
        return;
      }
      try {
        const job = await api.startSopJob(lessonId, kind, classId, redo);
        updateJobs((prev) => {
          if (job.slot) {
            // A second click joins the running job: it is already in the list.
            const redoList = prev.redo.filter((j) => j.id !== job.id);
            return { ...prev, redo: [...redoList, job] };
          }
          return { ...prev, [kind]: job };
        });
      } catch (err) {
        setJobError((prev) => ({ ...prev, [kind]: errorMessage(err) }));
      }
    },
    [flush, lessonId, classId, updateJobs],
  );

  const decide = useCallback(
    (kind: SopJobKind, itemIndex: number, decision: DecisionKind, revisedContent?: string, jobId?: number) => {
      const current = jobsRef.current;
      const job: SopJob | null | undefined =
        jobId === undefined ? (current[kind] as SopJob | null) : current.redo.find((j) => j.id === jobId);
      if (!job) return;
      if (job.decided.includes(itemIndex)) return;
      updateJobs((prev) => {
        const mark = (j: SopJob): SopJob => (j.id === job.id ? { ...j, decided: [...j.decided, itemIndex] } : j);
        const top = prev[kind] as SopJob | null;
        return {
          ...prev,
          [kind]: top ? mark(top) : top,
          redo: prev.redo.map(mark),
        };
      });
      const interactionId = job.result?.interaction_id;
      if (interactionId != null) {
        // Research logging never blocks the teacher: a failed decision log is dropped.
        void api
          .sendDecision(interactionId, { item_index: itemIndex, decision, revised_content: revisedContent })
          .catch(() => undefined);
      }
      logScaffold(SCAFFOLD[kind], decision === "reject" ? "skip" : "use", { trigger: `${decision}-${itemIndex}` });
    },
    [updateJobs],
  );

  const refreshJob = useCallback(
    async (id: number) => {
      try {
        const job = await api.getSopJob(id);
        if (!mounted.current) return;
        updateJobs((prev) =>
          job.slot
            ? { ...prev, redo: prev.redo.map((candidate) => (candidate.id === id ? job : candidate)) }
            : prev[job.kind]?.id === id
              ? { ...prev, [job.kind]: job }
              : prev,
        );
      } catch {
        // The next poll tries again.
      }
    },
    [updateJobs],
  );

  const reload = useCallback(() => {
    setStatus("loading");
    setLoadSeq((n) => n + 1);
  }, []);

  const savedAt = useMemo(() => {
    const times = [contentSave.savedAt, materialSave.savedAt].filter((t): t is string => !!t);
    return times.length > 0 ? times.sort()[times.length - 1] ?? null : null;
  }, [contentSave.savedAt, materialSave.savedAt]);

  return {
    status,
    loadError,
    reload,
    refreshJob,
    material,
    materialDeleted,
    materialExam,
    pickMaterial,
    draft,
    setDraft,
    content,
    update,
    jobs,
    jobError,
    startJob,
    decide,
    worksheetSettings,
    worksheetSuggested,
    dirty: contentSave.dirty || materialSave.dirty,
    saving: contentSave.saving || materialSave.saving,
    saveError: materialSave.error ?? contentSave.error,
    savedAt,
    flush,
  };
}
