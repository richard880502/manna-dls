// 學習單產生器 (docs/API.md Phase 2.3). The label sets are the product spec's §5, word for word:
// they must never be renamed, merged or split, and nothing may be added to them.
import type {
  ExitKind,
  InfoFunction,
  WsAudience,
  WsAutoField,
  WsBlockKind,
  WsJobStep,
  WsLevel,
  WsScaffoldType,
  WsSupportKind,
} from "../../api/types";

/** §5.1 素材類型 */
export const MATERIAL_TYPES = ["閱讀文本", "聽力素材", "影片素材", "圖像素材", "資料／數據"] as const;

/** §5.2 學生任務: the five sub-headings only arrange the chips; every label is one flat option. */
export const STUDENT_TASK_GROUPS: ReadonlyArray<{ title: string; labels: readonly string[] }> = [
  { title: "語言與內容學習", labels: ["理解內容", "字彙練習", "文法／句型練習"] },
  { title: "思考與資訊處理", labels: ["比較／分類", "推論／預測", "評估／提出理由", "蒐集資料", "整理／分析資料"] },
  { title: "互動與合作", labels: ["討論／分享", "小組共同完成"] },
  { title: "表達與成果", labels: ["寫作", "製作成果", "成果發表"] },
  { title: "反思與評量", labels: ["學習反思", "自我評量", "同儕互評"] },
];
export const STUDENT_TASKS: readonly string[] = STUDENT_TASK_GROUPS.flatMap((g) => g.labels);

/** §5.3 作答方式 */
export const ANSWER_FORMATS = [
  "填空題",
  "選擇題",
  "是非題",
  "配對題",
  "簡答題",
  "表格整理",
  "圖像組織",
  "段落寫作",
] as const;

/** §5.4 產生設定 (the seventh label is the heading of the three version chips). */
export const GENERATION_SETTINGS = [
  "加入暖身活動",
  "顯示學習目標",
  "提供引導問題",
  "顯示作答示例",
  "提供字詞表",
  "提供句型框架",
] as const;
export const VERSIONS_HEADING = "產生基礎版／一般版／進階版";

export const LEVELS: readonly WsLevel[] = ["basic", "standard", "advanced"];
export const LEVEL_LABEL: Record<WsLevel, string> = { basic: "基礎版", standard: "一般版", advanced: "進階版" };
export const AUDIENCE_LABEL: Record<WsAudience, string> = { student: "學生版", teacher: "教師版" };

// ---------------------------------------------------------------- 差異化學習單 (docs/SIOP_DESIGN_RULES.md 三)

/** The settings' note on the versions of a 差異化學習單 (T0, T9). */
export const TIERED_VERSIONS_NOTE =
  "差異化學習單固定做基礎版、一般版、進階版三個版本：三個版本目標與題目相同，差在提示與支持的多寡。學生版只印 A、B、C 版，不印程度名稱。";

/** The answer formats a 差異化學習單 uses (open answers only), in the API's order (`OPEN_FORMATS`). */
export const TIERED_FORMATS = ["簡答題", "段落寫作", "表格整理", "圖像組織"] as const;

/** Removed scaffolds a block keeps for 恢復 (oldest dropped first); the API keeps as many. */
export const MAX_REMOVED_SCAFFOLDS = 20;

/**
 * The neutral code a version's student sheet prints (T9): 「A」「B」「C」 by its place in the
 * worksheet's `student_order` (random for a 差異化學習單) when that lists exactly its versions,
 * else among `levels`; null when there is only one version (the server's rule).
 */
export function versionCode(
  levels: readonly WsLevel[],
  level: WsLevel,
  studentOrder: readonly WsLevel[] = [],
): string | null {
  if (levels.length < 2 || !levels.includes(level)) return null;
  const sameVersions =
    studentOrder.length === levels.length && levels.every((l) => studentOrder.filter((o) => o === l).length === 1);
  const order = sameVersions ? studentOrder : levels;
  const i = order.indexOf(level);
  return i < 0 ? null : String.fromCharCode(65 + i);
}

/**
 * The worksheet's versions in the order of the codes their student sheets print (A, B, C; #572),
 * so the tabs read like the paper; as given when there is only one version.
 */
export function levelsByCode(levels: readonly WsLevel[], studentOrder: readonly WsLevel[] = []): WsLevel[] {
  if (levels.length < 2) return [...levels];
  const codeOf = (l: WsLevel) => versionCode(levels, l, studentOrder) ?? "";
  return [...levels].sort((a, b) => codeOf(a).localeCompare(codeOf(b)));
}

/** What the student sheet prints: 「Version A」 (「Version」 keeps it apart from the block letters). */
export const studentVersionName = (code: string) => `Version ${code}`;

/** The code in the teacher's words: 「A 版」. */
export const versionLabel = (code: string) => `${code} 版`;

/**
 * A version in the teacher's words with the code its student sheet prints (#538): 「基礎版（A）」,
 * so the level the screen shows and the 「Version A」 on paper can be matched (the paper never
 * names the level, T9); just the level when the sheet has one version.
 */
export const levelWithCode = (level: WsLevel, code: string | null) =>
  code ? `${LEVEL_LABEL[level]}（${code}）` : LEVEL_LABEL[level];

/** The support forms, from most to least (T3), in the teacher's words. */
export const SUPPORT_KIND_LABEL: Record<WsSupportKind, string> = {
  cloze: "預填克漏字",
  word_bank: "字庫",
  sentence_frame: "句型框架",
  sentence_starter: "句首",
  none: "不給支持",
};

/** The forms each version may use. */
export const SUPPORT_KINDS_FOR: Record<WsLevel, readonly WsSupportKind[]> = {
  basic: ["cloze", "word_bank", "sentence_frame"],
  standard: ["word_bank", "sentence_frame", "sentence_starter"],
  advanced: ["sentence_starter", "none"],
};

export const AUTO_FIELD_LABEL: Record<WsAutoField, string> = {
  material_types: "素材類型",
  student_tasks: "學生任務",
  answer_formats: "作答方式",
  generation: "產生設定",
  levels: "版本",
  minutes: "份量",
};

export const STEP_LABEL: Record<WsJobStep, string> = {
  tasks: "逐段的問題與任務",
  warmup: "暖身活動",
  scaffolds: "鷹架",
  exit_ticket: "Exit ticket",
  template: "照版型產生各區塊",
  bloom: "依 Bloom 層次出題",
  bloom_check: "檢查題目的 Bloom 層次",
};

export const SCAFFOLD_TYPE_LABEL: Record<WsScaffoldType, string> = {
  verbal: "語言鷹架",
  instructional: "教學鷹架",
  procedural: "程序鷹架",
};

export const INFO_FUNCTION_LABEL: Record<InfoFunction, string> = {
  discover: "發現資訊",
  organize: "整理資訊",
  analyze: "分析資訊",
  compare: "比較資訊",
  create: "創造資訊",
};

export const EXIT_KIND_LABEL: Record<ExitKind, string> = {
  formative: "形成性評量",
  reflection: "學生反思",
  questions: "蒐集問題",
};

export const BLOCK_KIND_LABEL: Record<WsBlockKind, string> = {
  warmup: "暖身",
  activity: "活動",
  exit_ticket: "Exit ticket",
};
