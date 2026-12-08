// 學習單產生之後，還需要老師的事：哪些區塊在等她，以及對話裡那張卡片問的話。
import type { WorksheetContent } from "../api/types";
import { sheetBlockNames } from "../components/draftReview/DraftCheckSide";
import { readJson, writeJson } from "./storage";
import { needsMaterial } from "./templates";

export type PrepDecisionKind = "material" | "failed";
export interface PrepDecision {
  /** `${blockId}:${kind}` */
  key: string;
  blockId: string;
  kind: PrepDecisionKind;
  /** How the page names the block: 「A 區」, the title in 「」, or 「第 n 區」. */
  name: string;
  /** The block's own notice. */
  message: string;
}

/** The kept answers' storage key, one per worksheet. */
const DECISIONS_PREFIX = "manna_prep_decisions:";

/** What still needs the teacher, in the worksheet's order. Blocks that are switched off are left out. */
export function prepDecisions(content: WorksheetContent): PrepDecision[] {
  const names = sheetBlockNames(content);
  const out: PrepDecision[] = [];
  for (const block of content.blocks) {
    const named = names.get(block.id);
    if (!named || named.off) continue;
    const message = block.message ?? "";
    // A block that says nothing is done, whatever it holds.
    if (message === "") continue;
    if (needsMaterial(message)) {
      out.push({ key: `${block.id}:material`, blockId: block.id, kind: "material", name: named.name, message });
      continue;
    }
    // A step that failed says why and left nothing behind; a block with items was written.
    if (block.items.length > 0) continue;
    out.push({ key: `${block.id}:failed`, blockId: block.id, kind: "failed", name: named.name, message });
  }
  return out;
}

/** The keys she answered 「我自己寫」 or 「先不處理」 to, for this worksheet (sessionStorage). */
export function loadDismissed(worksheetId: number): string[] {
  const stored = readJson(DECISIONS_PREFIX + worksheetId, "session");
  if (!Array.isArray(stored)) return [];
  return stored.filter((entry): entry is string => typeof entry === "string");
}

export function saveDismissed(worksheetId: number, keys: string[]): void {
  writeJson(DECISIONS_PREFIX + worksheetId, keys, "session");
}

export const DECISION_STEP = (left: number) => (left > 1 ? `Manna 想請你決定（還有 ${left} 件）` : "Manna 想請你決定");
export const DECISION_Q: Record<PrepDecisionKind, (name: string) => string> = {
  material: (name) => `${name}需要你提供素材，要怎麼處理？`,
  failed: (name) => `${name}沒有產生成功，要怎麼處理？`,
};
export const DECISION_GIVE = "把素材交給 Manna";
export const DECISION_GIVE_HINT = "上傳檔案、從教材挑選或貼上文字，Manna 依素材寫這一區的題目";
export const DECISION_AGAIN = "重新產生";
export const DECISION_AGAIN_HINT = "請 Manna 再寫一次這一區";
export const DECISION_SELF = "我自己寫";
export const DECISION_SELF_HINT = "到學習單的這一區直接改";
export const DECISION_LATER = "先不處理";
export const DECISION_LATER_HINT = "提醒會留在學習單上";
export const DECISION_WHERE_Q = "素材在哪裡？";
export const DECISION_WAY_HINT = { upload: "Word、PDF 或圖片", library: "平台教材，或你以前放過的", paste: "直接貼上文字，例如影片的逐字稿" } as const;
export const DECISION_BACK = "回上一步";
export const DECISION_NOT_SENT = (reason: string | null) => `沒有交成功：${reason ?? "請再試一次。"}`;

/** What the worksheet itself says about a block written from the teacher's own material. */
export const SUPPLIED_NOTE = (title: string) => `這一區依你提供的素材《${title}》出題。`;
