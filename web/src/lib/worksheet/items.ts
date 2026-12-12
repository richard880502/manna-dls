import type {
  WorksheetBrief,
  WorksheetContent,
  WorksheetSettings,
  WsItem,
  WsLevel,
  WsOrigin,
  WsSupportKind,
} from "../../api/types";

export const emptySettings = (): WorksheetSettings => ({
  material_types: [],
  student_tasks: [],
  answer_formats: [],
  generation: [],
  levels: [],
  minutes: null,
  output: "worksheet",
  bloom: [],
  question_count: null,
  bloom_counts: null,
  content_objective: null,
  language_objective: null,
});

export const emptyBrief = (): WorksheetBrief => ({ tasks: [], warmup: [], vocabulary: [], exit_ticket: [] });

export const emptyWorksheetContent = (): WorksheetContent => ({
  objectives: [],
  show_objectives: true,
  blocks: [],
  levels: [],
  chosen: null,
  notices: [],
});

export function briefIsEmpty(brief: WorksheetBrief): boolean {
  return (
    brief.tasks.length === 0 &&
    brief.warmup.length === 0 &&
    brief.vocabulary.length === 0 &&
    brief.exit_ticket.length === 0
  );
}

/** Adds or removes `value`, keeping the order of `order` (the spec's order). */
export function toggleIn<T extends string>(list: readonly T[], value: T, order: readonly T[]): T[] {
  const next = list.includes(value) ? list.filter((v) => v !== value) : [...list, value];
  return order.filter((v) => next.includes(v));
}

let idCounter = 0;
/** A short id, unique in this document for all practical purposes. */
export function newId(prefix: string): string {
  idCounter += 1;
  return `${prefix}${Date.now().toString(36)}${idCounter.toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
}

/** Editing something Manna produced makes it 「Manna 產生後教師改過」; the teacher's own stays theirs. */
export function editedOrigin(origin: WsOrigin): WsOrigin {
  return origin === "ai" ? "ai_edited" : origin;
}

export const isFromManna = (origin: WsOrigin) => origin !== "teacher";

/** The form each version of a new 差異化學習單 question starts with (the most each version may use). */
const NEW_TIER_KIND: Record<WsLevel, WsSupportKind> = {
  basic: "sentence_frame",
  standard: "sentence_starter",
  advanced: "none",
};

/**
 * A question the teacher adds. In a 差異化學習單 (`tiered`) it has its part in every version, so
 * the version's support form can be chosen and filled in like the generated ones.
 */
export function newItem(levels: WsLevel[], tiered = false): WsItem {
  return {
    id: newId("i"),
    answer_format: "簡答題",
    prompt: "",
    options: [],
    answer: "",
    evidence: "",
    purpose: null,
    levels: [...levels],
    origin: "teacher",
    bloom: null,
    hint: "",
    ...(tiered
      ? {
          tiers: levels.map((level) => ({
            level,
            support_kind: NEW_TIER_KIND[level],
            model_sentence: "",
            support: [],
            word_bank: [],
            answer: "",
            scoring: "",
          })),
        }
      : {}),
  };
}
