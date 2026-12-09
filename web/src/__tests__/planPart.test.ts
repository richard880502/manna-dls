import { expect, it } from "vitest";
import type { ActivityPlan, ActivityStep, SiopCheck } from "../api/types";
import { planEditedSince, planPartText, planPartValue, withPart } from "../lib/prep";

const plan = (over: Partial<ActivityPlan> = {}): ActivityPlan => ({
  title: "認識動物",
  goals: [],
  steps: [],
  curriculum: [],
  ...over,
});

/** 第 1 版的步驟：沒有第 4 版才有的 bloom、grouping、roles、monitoring、skills、scaffolding。 */
const oldStep: ActivityStep = {
  phase: "引起動機",
  title: "看圖說說看",
  minutes: 5,
  idea: "用圖片引起動機",
  options: [],
  script: [],
  stuck_tip: "",
};

const check = (created_at: string): SiopCheck => ({
  id: 1,
  run_no: 1,
  status: "done",
  error: null,
  worksheet_version_no: null,
  items: [],
  interaction_id: null,
  created_at,
  finished_at: null,
});

it.each([
  {
    name: "舊規劃的目標（只有 text）",
    plan: plan({ goals: [{ text: "學生能讀出單字", curriculum_codes: ["5-2-01"] }] }),
    ref: { part: "goals" } as const,
    value: [{ zh: "學生能讀出單字", en: "", relation: "" }],
  },
  {
    name: "沒有第 4 版欄位的步驟",
    plan: plan({ steps: [oldStep] }),
    ref: { part: "step", index: 0 } as const,
    value: { ...oldStep, bloom: [], grouping: "", roles: [], monitoring: "", skills: [], scaffolding: "" },
  },
  {
    name: "空的課前準備",
    plan: plan(),
    ref: { part: "prepare" } as const,
    value: { key_vocabulary: [], materials: [], higher_order_questions: [], background: "" },
  },
  {
    name: "空的複習與評量",
    plan: plan(),
    ref: { part: "review" } as const,
    value: { review: "", assessment: "" },
  },
])("$name", ({ plan: p, ref, value }) => {
  expect(planPartValue(p, ref)).toEqual(value);
});

/** Manna 建議的那一部分換進課堂活動後，卡片上「複製」寫出來的文字就有它。 */
it.each([
  {
    name: "學習目標",
    plan: plan({ goals: [{ kind: "content", zh: "舊目標", en: "", curriculum_codes: [] }] }),
    ref: { part: "goals" } as const,
    after: [{ zh: "新目標", en: "", relation: "" }],
    shown: "新目標",
  },
  {
    name: "課前準備",
    plan: plan(),
    ref: { part: "prepare" } as const,
    after: { key_vocabulary: [{ word: "habitat", zh: "棲地" }], materials: [], higher_order_questions: [], background: "" },
    shown: "habitat",
  },
  {
    name: "第 1 步",
    plan: plan({ steps: [oldStep] }),
    ref: { part: "step", index: 0 } as const,
    after: { ...oldStep, idea: "用圖片猜動物" },
    shown: "用圖片猜動物",
  },
  {
    name: "複習與評量",
    plan: plan(),
    ref: { part: "review" } as const,
    after: { review: "字卡配對", assessment: "" },
    shown: "字卡配對",
  },
])("$name", ({ plan: p, ref, after, shown }) => {
  expect(planPartText(withPart(p, ref, after), ref)).toContain(shown);
});

it.each([
  { name: "沒改過", editedAt: null, expected: false },
  { name: "檢核之前改過", editedAt: "2024-05-01T09:00:00Z", expected: false },
  { name: "檢核之後改過", editedAt: "2024-05-01T11:00:00Z", expected: true },
])("$name", ({ editedAt, expected }) => {
  expect(planEditedSince(check("2024-05-01T10:00:00Z"), editedAt)).toBe(expected);
});
