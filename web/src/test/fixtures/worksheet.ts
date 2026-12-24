import type { WorksheetContent, WorksheetImages, WorksheetState, WorksheetSummary, WsAudience, WsBlock, WsItem, WsJob, WsProposal, WsSheet, WsSlotImage, WsTemplateSummary } from "../../api/types";
import { emptyBrief, emptySettings, emptyWorksheetContent } from "../../lib/worksheet";
import type { MockCall } from "../mockApi";

const SAVED_AT = "2026-11-15T08:00:00Z";

/** The one-paragraph story as pasted text. */
export const pastedUmbrella: WorksheetState["material"] = {
  title: "The Umbrella Stand",
  paragraphs: [{ id: "p1", text: "Mrs. Lin put an umbrella stand outside her shop." }],
  source: { kind: "pasted", lesson_id: null, material_version_no: null, note: "" },
};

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
    version_code: null,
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
    prep_session_id: null,
    progress: null,
    template: null,
    request: "",
    images: { slots: [], enabled: false, regenerations_left: 0 },
    remixed_from: null,
    composed_from: [],
    block_sources: [],
    draft_review: null,
    undoable: [],
    sop_sync: { linked: false, changes: 0 },
    ...overrides,
  };
}

/** A made worksheet of no lesson, as 我的備課 lists it. */
export function worksheetSummary(overrides: Partial<WorksheetSummary> = {}): WorksheetSummary {
  return {
    id: 21,
    title: "獨立的學習單",
    filename: "x",
    lesson: null,
    class_id: null,
    generated: true,
    levels: ["standard"],
    version_no: 1,
    created_at: "2026-11-10T08:00:00Z",
    updated_at: "2026-11-10T09:00:00Z",
    prep_session_id: null,
    ...overrides,
  };
}

/** A personal template that has been read. */
export function templateSummary(overrides: Partial<WsTemplateSummary> = {}): WsTemplateSummary {
  return {
    scope: "personal",
    category: "",
    tags: [],
    id: 9,
    title: "L2 學習單版型",
    status: "ready",
    section_count: 3,
    source_material: { id: 4, title: "L2 學習單" },
    version_no: 1,
    updated_at: "2026-11-14T08:00:00Z",
    ...overrides,
  };
}

/** A queued job of worksheet 5. */
export const wsJob = (id: number, step: WsJob["step"], extra: Partial<WsJob> = {}): WsJob => ({
  id,
  worksheet_id: 5,
  run_no: 1,
  step,
  block_id: null,
  status: "queued",
  outcome: null,
  phase: "",
  message: null,
  interaction_id: null,
  context: [],
  started_at: null,
  finished_at: null,
  ...extra,
});

export const editorItem = (id: string, prompt: string, extra: Partial<WsItem> = {}): WsItem => wsItem(id, prompt, {
  answer_format: "簡答題",
  answer: `Answer to ${id}`,
  levels: ["basic", "standard"],
  bloom: null,
  hint: "",
  ...extra,
});

export const editorBlock = (id: string, title: string, items: WsItem[], extra: Partial<WsBlock> = {}): WsBlock => wsBlock(id, {
  title,
  items,
  ...extra,
});

/** A generated worksheet as the editor opens it. */
export function editorState(content: WorksheetContent, extra: Partial<WorksheetState> = {}): WorksheetState {
  return worksheetState({
    generated: true,
    levels: content.levels,
    version_no: 2,
    created_at: "2026-11-18T08:00:00Z",
    updated_at: "2026-11-18T08:00:00Z",
    material: pastedUmbrella,
    saved_at: "2026-11-18T08:00:00Z",
    content,
    ...extra,
  });
}

/** A block with one 簡答題; the picture slots come from `extra`. */
export const pictureBlock = (id: string, extra: Partial<WsBlock>): WsBlock => wsBlock(id, {
  items: [
    wsItem(`${id}-i1`, `Question of ${id}`, {
      answer_format: "簡答題",
      levels: ["standard"],
    }),
  ],
  ...extra,
});

/** Two blocks with three picture slots, for `initialImages`: one drawn, one skipped, one failed. */
function pictureContent(): WorksheetContent {
  return worksheetContent([
    pictureBlock("b1", {
      title: "Paragraph 1: Find",
      instructions: "Read paragraph 1.",
      image_slots: [
        {
          id: "b1-p1",
          kind: "scene",
          purpose_zh: "幫助學生想像下雨的店門口",
          prompt_en: "A girl with an umbrella outside a small shop.",
          alt_en: "A girl with an umbrella outside a shop",
          caption: "Look at the umbrella stand.",
        },
      ],
    }),
    pictureBlock("b2", {
      title: "Paragraph 2: Where",
      image_slots: [
        {
          id: "b2-p1",
          kind: "photo_needed",
          purpose_zh: "讓學生看出故事發生的城市",
          prompt_en: "A map of the town.",
          alt_en: "A map of the town",
          caption: "",
        },
        {
          id: "b2-p2",
          kind: "object",
          purpose_zh: "一把傘",
          prompt_en: "An umbrella.",
          alt_en: "An umbrella",
          caption: "",
        },
      ],
    }),
  ], {
    show_objectives: false,
    levels: ["standard"],
  });
}

export const slotImage = (slot_id: string, block_id: string, extra: Partial<WsSlotImage>): WsSlotImage => ({
  slot_id,
  block_id,
  status: "done",
  source: "generated",
  image_id: null,
  width: 48,
  height: 32,
  message: null,
  updated_at: "2026-11-17T08:00:00Z",
  ...extra,
});

export const worksheetImages = (slots: WsSlotImage[], extra: Partial<WorksheetImages> = {}): WorksheetImages => ({
  enabled: true,
  regenerations_left: 3,
  slots,
  ...extra,
});

export const initialImages = () =>
  worksheetImages([
    slotImage("b1-p1", "b1", { image_id: 31 }),
    slotImage("b2-p1", "b2", {
      status: "skipped",
      source: "none",
      message: "這裡需要真實、準確的照片（地圖、國旗、真實人物或地標、歷史照片），Manna 不會自己畫；請上傳一張。",
    }),
    slotImage("b2-p2", "b2", { status: "failed", message: "產圖服務暫時無法使用（HTTP 503）；可以稍後按「重畫」，或上傳自己的圖。" }),
  ]);

export function pictureWorksheet(overrides: Partial<WorksheetState> = {}): WorksheetState {
  return worksheetState({
    generated: true,
    levels: ["standard"],
    version_no: 2,
    created_at: "2026-11-17T08:00:00Z",
    updated_at: "2026-11-17T08:00:00Z",
    material: pastedUmbrella,
    versions_count: 2,
    saved_at: "2026-11-17T08:00:00Z",
    content: pictureContent(),
    images: initialImages(),
    ...overrides,
  });
}

// The same two-section worksheet backs the revision and prep-image tests.
export const umbrellaRevisionItem = (id: string, prompt: string) =>
  wsItem(id, prompt, { answer_format: "簡答題", answer: `Answer to ${id}`, levels: ["standard"] });

const umbrellaRevisionItems = () => [
  umbrellaRevisionItem("b2-1", "Why did Mrs. Lin start the stand?"),
  umbrellaRevisionItem("b2-2", "What did the neighbors expect would happen?"),
];

const UMBRELLA_WARMUP = "Have you ever borrowed an umbrella?";

export const umbrellaRevisionContent = (items = umbrellaRevisionItems()) =>
  worksheetContent([
    wsBlock("w", { kind: "warmup", title: "Warm-up", items: [umbrellaRevisionItem("w-1", UMBRELLA_WARMUP)] }),
    wsBlock("b2", { title: "Paragraph 1: Find", instructions: "Read paragraph 1.", items }),
  ], { show_objectives: false, levels: ["standard"] });

export const umbrellaMaterial = (title: string): WorksheetState["material"] => ({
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
        steps_lead: "",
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
        steps_lead: "",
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

export const umbrellaRevisedItems = () => [
  umbrellaRevisionItems()[0]!,
  umbrellaRevisionItem("b2-2", "Did the neighbors think the umbrellas would stay?"),
];

export const umbrellaRevisionProposal = (status: WsProposal["status"], overrides: Partial<WsProposal> = {}): WsProposal => {
  const before = umbrellaRevisionContent().blocks[1]!;
  const proposed = status === "running" || status === "failed" ? null : { ...before, items: umbrellaRevisedItems() };
  return {
    id: 90,
    worksheet_id: 11,
    block_id: "b2",
    status,
    instruction: "",
    comment_ids: [41],
    whole_block: false,
    origin: "teacher",
    round: 1,
    reply: status === "proposed" ? "已把第 3 題改簡單。" : "",
    error: status === "failed" ? "Manna 沒有改動這一區：你想改成哪一種題型？" : null,
    base_version_no: 3,
    before,
    block: proposed,
    changes: proposed
      ? {
          title: false,
          instructions: false,
          extras: [],
          items: [
            { id: "b2-1", change: "kept" },
            { id: "b2-2", change: "modified" },
          ],
        }
      : null,
    picture_actions: [],
    images: [],
    undone_at: null,
    interaction_id: 300,
    accepted_version_no: null,
    created_at: "2026-11-15T09:00:00Z",
    finished_at: null,
    decided_at: null,
    ...overrides,
  };
};

export const umbrellaRevisionSheetRoute = (items?: WsItem[]) => (call: MockCall) =>
  umbrellaRevisionSheet(new URL(call.url, "http://x").searchParams.get("audience") as WsAudience, items);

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
      steps_lead: "",
      vocabulary: [],
      supports: [],
      items: [{ id: "b2-1", no: 1, answer_format: "簡答題", prompt: "Why?", options: [], lines: 2 }],
    }],
  });
