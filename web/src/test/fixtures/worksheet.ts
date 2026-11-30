import type { WorksheetContent, WorksheetState, WsAudience, WsBlock, WsItem, WsSheet } from "../../api/types";
import { emptyBrief, emptySettings, emptyWorksheetContent } from "../../lib/worksheet";

const SAVED_AT = "2026-11-15T08:00:00Z";

export function wsItem(id: string, prompt: string, overrides: Partial<WsItem> = {}): WsItem {
  return {
    id,
    prompt,
    answer_format: null,
    options: [],
    answer: "",
    evidence: "",
    purpose: null,
    levels: [],
    origin: "ai",
    ...overrides,
  };
}

export function wsBlock(id: string, overrides: Partial<WsBlock> = {}): WsBlock {
  return {
    id,
    kind: "activity",
    enabled: true,
    title: "",
    instructions: "",
    paragraph_ids: [],
    info_function: null,
    student_tasks: [],
    objective_ids: [],
    vocabulary: [],
    items: [],
    scaffolds: [],
    teacher_notes: "",
    origin: "ai",
    message: null,
    sop_block_id: null,
    ...overrides,
  };
}

export function worksheetContent(
  blocks: WsBlock[] = [],
  overrides: Partial<Omit<WorksheetContent, "blocks">> = {},
): WorksheetContent {
  return { ...emptyWorksheetContent(), blocks, ...overrides };
}

export function wsSheet(audience: WsAudience, overrides: Partial<Omit<WsSheet, "audience">> = {}): WsSheet {
  return {
    title: "The Umbrella Stand",
    level: "standard",
    audience,
    objectives: [],
    blocks: [],
    ...overrides,
  };
}

export function worksheetState(overrides: Partial<WorksheetState> = {}): WorksheetState {
  return {
    id: 5,
    title: "The Umbrella Stand",
    filename: "The Umbrella Stand_學習單",
    lesson: null,
    class_id: null,
    generated: false,
    levels: [],
    version_no: 1,
    created_at: SAVED_AT,
    updated_at: SAVED_AT,
    material: {
      title: "The Umbrella Stand",
      paragraphs: [],
      source: { kind: "pasted", lesson_id: null, material_version_no: null, note: "" },
    },
    settings: emptySettings(),
    suggested: emptySettings(),
    brief: emptyBrief(),
    versions_count: 1,
    saved_at: SAVED_AT,
    content: worksheetContent(),
    jobs: [],
    running: false,
    undoable: [],
    sop_sync: { linked: false, changes: 0 },
    ...overrides,
  };
}

// The same two-section worksheet backs the revision and prep-image tests.
export const umbrellaRevisionItem = (id: string, prompt: string) =>
  wsItem(id, prompt, { answer_format: "簡答題", answer: `Answer to ${id}`, levels: ["standard"] });

export const umbrellaRevisionItems = () => [
  umbrellaRevisionItem("b2-1", "Why did Mrs. Lin start the stand?"),
  umbrellaRevisionItem("b2-2", "What did the neighbors expect would happen?"),
];

const UMBRELLA_WARMUP = "Have you ever borrowed an umbrella?";

export const umbrellaRevisionContent = (items = umbrellaRevisionItems()) =>
  worksheetContent([
    wsBlock("w", { kind: "warmup", title: "Warm-up", items: [umbrellaRevisionItem("w-1", UMBRELLA_WARMUP)] }),
    wsBlock("b2", { title: "Paragraph 1: Find", instructions: "Read paragraph 1.", items }),
  ], { show_objectives: false, levels: ["standard"] });

const umbrellaMaterial = (title: string): WorksheetState["material"] => ({
  title,
  paragraphs: [{ id: "p1", text: "Mrs. Lin put an umbrella stand outside her shop." }],
  source: { kind: "library", lesson_id: null, material_version_no: null, note: "", material_id: 5 },
});

export const umbrellaRevisionWorksheet = (overrides: Partial<WorksheetState> = {}) =>
  worksheetState({
    id: 11,
    generated: true,
    levels: ["standard"],
    version_no: 3,
    versions_count: 3,
    material: umbrellaMaterial("The Umbrella Stand"),
    content: umbrellaRevisionContent(),
    prep_session_id: 7,
    ...overrides,
  });

export const umbrellaRevisionSheet = (audience: WsAudience, items = umbrellaRevisionItems()) =>
  wsSheet(audience, {
    blocks: [
      {
        id: "w",
        kind: "warmup",
        label: "A",
        title: "Warm-up",
        instructions: "",
        steps: [],
        vocabulary: [],
        supports: [],
        items: [{ id: "w-1", no: 1, answer_format: "簡答題", prompt: UMBRELLA_WARMUP, options: [], lines: 2 }],
      },
      {
        id: "b2",
        kind: "activity",
        label: "B",
        title: "Paragraph 1: Find",
        instructions: "Read paragraph 1.",
        steps: [],
        vocabulary: [],
        supports: [],
        items: items.map((item, index) => ({
          id: item.id,
          no: index + 2,
          answer_format: item.answer_format,
          prompt: item.prompt,
          options: [],
          lines: 3,
        })),
      },
    ],
  });

// A one-section worksheet with three saved versions, shared by the history and prep-edit tests.
export const versionedPrepWorksheet = (prompt: string, version = 3, running = false) =>
  worksheetState({
    id: 11,
    title: "學習單一",
    filename: "學習單一",
    generated: true,
    levels: ["standard"],
    version_no: version,
    created_at: "2026-11-25T08:00:00Z",
    updated_at: "2026-11-25T08:00:00Z",
    material: umbrellaMaterial("學習單一"),
    versions_count: version,
    saved_at: "2026-11-25T08:00:00Z",
    content: worksheetContent([wsBlock("b2", {
      title: "Paragraph 1",
      instructions: "Read it.",
      items: [wsItem("b2-1", prompt, { answer_format: "簡答題", levels: ["standard"] })],
    })], { levels: ["standard"] }),
    running,
    prep_session_id: 7,
  });

export const versionedPrepSheet = (audience: WsAudience) =>
  wsSheet(audience, {
    title: "學習單一",
    blocks: [{
      id: "b2",
      kind: "activity",
      label: "C",
      title: "Paragraph 1",
      instructions: "Read it.",
      steps: [],
      vocabulary: [],
      supports: [],
      items: [{ id: "b2-1", no: 1, answer_format: "簡答題", prompt: "Why?", options: [], lines: 2 }],
    }],
  });
