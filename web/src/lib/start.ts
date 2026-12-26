// The guided start (issue #321): the words the home page's chat window shows and the small pure rules
// behind it. Every fixed string lives here so the tests can read the same words the page shows.
import type { MaterialWay } from "../api/types";
import type { HomeTool, ReadingMode, SheetKind } from "./create";
import { HOME_TOOLS } from "./create";
import type { HomeDraft } from "./longMaterial";
import { START_LAST_MODE_KEY, START_LEVEL_KEY, readStored, writeStored } from "./storage";

/**
 * Where a tile starts from: the home page's chat window, opened on this tool and nothing else. The
 * path names the tool (so the link says where it goes, #567) and StartPage turns it into the home
 * page's chat window on that tool.
 */
export const startLink = (tool: ChatTool): { to: string } => ({
  to: `/start/${tool}`,
});

export const isHomeTool = (value: string | null | undefined): value is HomeTool =>
  (HOME_TOOLS as readonly string[]).includes(value ?? "");

/** The tools the chat window asks about: the three home tiles, plus 「幫我檢核初稿」. */
export type ChatTool = HomeTool | "review";

/** A tool the chat window can ask about (a home tile, or the review). */
export const isChatTool = (value: string | null | undefined): value is ChatTool =>
  isHomeTool(value) || value === "review";

/**
 * The tool a kept draft belongs to: its tile when it is a home tile, 照我的範本設計 when it
 * holds a sample, else Manna 幫我設計.
 */
export function startToolOf(draft: HomeDraft | null): HomeTool {
  const tool = draft?.clicked?.tool;
  if (tool === "mimic" || tool === "stepwise") return tool;
  if (draft?.sample && tool !== "worksheet") return "mimic";
  return "worksheet";
}

/** The questions of the chat window, in the order a tool asks them (「要做什麼」 is the first row). */
export type StepKey = "tool" | "draft" | "sample" | "article" | "sheet" | "long" | "kind" | "mode" | "words" | "pattern" | "rule" | "approach" | "confirm" | "lesson";

/** 學生什麼時候做？ as chosen last time on this browser (null: never). */
export function lastMode(): ReadingMode | null {
  const value = readStored(START_LAST_MODE_KEY);
  return value === "during" || value === "after" ? value : null;
}

export function rememberMode(mode: ReadingMode): void {
  writeStored(START_LAST_MODE_KEY, mode);
}

// ---------------------------------------------------------------- the words

/** The two steps Manna decides on after reading the material: they are not numbered questions. */
export const STEP_DISCOVERY = "Manna 讀完發現";
export const STEP_CONFIRM = "最後確認";
export const stepLine = (i: number, n: number): string => `第 ${i} 題，共 ${n} 題`;

export const ARTICLE_Q_WORKSHEET = "這次要用哪一篇文章？";
export const ARTICLE_Q_MIMIC = "這節課的課文是哪一篇？";
export const ARTICLE_Q_STEPWISE = "這節課要讀哪一篇文章？";
export const SAMPLE_Q = "要照哪一份學習單的樣式？";
export const longQuestion = (count: number): string => `這份課文有 ${count} 段，要怎麼用？`;
export const MODE_Q = "學生什麼時候做？";
export const KIND_Q = "這次要做哪一種？";
export const SHEET_KINDS: readonly { kind: SheetKind; label: string; hint: string }[] = [
  { kind: "reading", label: "閱讀學習單", hint: "讀懂課文，邊讀邊做或讀完再做" },
  { kind: "vocabulary", label: "單字學習單", hint: "教你選的字，從猜意思到自己造句" },
  { kind: "pattern", label: "句型學習單", hint: "教一個句型，從例句找規則到自己用" },
];
export const WORDS_Q = "這次要教哪些字？";
export const SUGGEST_WORDS = "請 Manna 從文章挑";
export const SUGGEST_BUSY = "Manna 正在讀文章…";
export const SUGGEST_LIST = "Manna 挑的字";
export const SUGGEST_ALL = "全部都選";
export const SUGGEST_FAILED = "Manna 這次沒有挑出來，請自己填。";
export const WORD_COUNT_Q = "要挑幾個字？";
export const WORD_COUNT_CUSTOM = "自己填";
export const WORD_COUNT_LABEL = "字數";
export const WORD_COUNT_HINT = "依大考中心字表，從第 3 級以上的字挑選。";
export const WORD_COUNT_ERROR = "請填 1 到 30 的數字。";
export const WORDS_DONE = "好了";
export const WORDS_MISSING = "請至少填一個字，或請 Manna 從文章挑。";
export const wordLevel = (level: number): string => `第 ${level} 級`;
export const PATTERN_Q = "這次要教哪個句型？";
export const PATTERN_LIST = "Manna 挑的句型";
export const RULE_Q = "句型的規則這樣寫對嗎？";
export const RULE_BUSY = "Manna 正在整理這個句型…";
export const RULE_FAILED = "Manna 這次沒有整理出來，請自己填。";
export const RULE_SENTENCES = "文章裡的句子";
export const RULE_USE = "就用這個";
export const RULE_AGAIN = "重新整理";
export const RULE_CONFIRMED = "已確認";
export const ROW_PATTERN = "句型";
export const ROW_RULE = "規則";
export const CONFIRM_Q = "可以開始了";
/** 「接下來可以」 on a finished worksheet: the other kind with the same article, by the kind it offers. */
export const SAME_ARTICLE: Record<SheetKind, string> = {
  reading: "用同一篇做閱讀學習單",
  vocabulary: "用同一篇做單字學習單",
  pattern: "用同一篇做句型學習單",
};
/** Under 可以開始了: the request box moved to the composer at the bottom of the chat. */
export const CONFIRM_NOTE = "還有要交代的，打在下面。";
export const LESSON_Q = "這節課放進哪個單元？";

export const HINT_ARTICLE_UPLOAD = "Word、PDF 或圖片";
export const HINT_ARTICLE_LIBRARY = "平台教材，或你以前放過的";
export const HINT_ARTICLE_PASTE = "直接貼上課文";

/** The line under each way to bring in a text, in both start flows (#396). */
export const ARTICLE_HINT: Record<MaterialWay, string> = {
  upload: HINT_ARTICLE_UPLOAD,
  library: HINT_ARTICLE_LIBRARY,
  paste: HINT_ARTICLE_PASTE,
};
export const HINT_LATER = "進去後，在第一步再放";
export const HINT_SAMPLE_UPLOAD = "你以前用過的學習單";
export const HINT_SAMPLE_TEMPLATE = "平台範本，或你存過的範本";
export const HINT_TAKE_AS_SAMPLE = "換成「照我的範本設計」，接著再放課文";
export const HINT_KEEP_AS_TEXT = "照一般課文出題";
export const HINT_PICK_PARAGRAPHS = "挑這節課要讀的段落";
export const HINT_EDIT_TEXT = "刪掉不需要的部分";
export const HINT_USE_ALL = "產生會比較久";

export const LATER = "之後再放";
export const USE_ALL = "全部都用";
export const TRY_EXEMPLAR = "用範例試試";
export const NO_EDIT = "不改了";
export const EDIT = "改";
export const LAST_TIME_TAG = "上次用這個";
export const START_GO = "開始產生";
/** The same button while the 備課 is being created. */
export const START_GO_BUSY = "建立中…";
/** The stepwise form's cancel: it goes back to the chat's first question. */
export const START_OVER = "重新選";
export const REQUEST_LABEL = "還有要交代 Manna 的嗎？（可以不寫）";
/** What the sheet step answers with when the file stays the article. */
export const SHEET_KEPT = "當成課文";
export const ANSWERS_LABEL = "已經決定的";

// ---------------------------------------------------------------- 這次的設定 (#328)

/**
 * The settings on 可以開始了, each a row with its value and 「改」, which asks for it in its own card
 * (the full form `/create/:tool` is no longer linked from here). Not changing one sends what the
 * home page always sent: nothing for it.
 */
export type SettingKey = "class" | "level" | "count" | "bloom" | "formats" | "pictures" | "extras" | "unit";

export const SETTINGS_LABEL = "這次的設定";
export const SETTING_LABEL: Record<SettingKey, string> = {
  class: "班級",
  level: "年級／程度",
  count: "題數",
  bloom: "思考層次（Bloom）",
  formats: "題型",
  pictures: "需要配圖",
  extras: "加選活動",
  unit: "單元",
};
export const SETTING_Q: Record<SettingKey, string> = {
  class: "這份學習單給哪個班級用？",
  level: "學生是幾年級、程度如何？",
  count: "要幾題？",
  bloom: "題目的思考層次要怎麼分配？",
  formats: "要哪些題型？（可以複選）",
  pictures: "哪裡需要配圖？（可以複選）",
  extras: "要加哪些活動？（可以複選）",
  unit: "這是哪個單元的？",
};
export const CLASS_NONE = "不指定";
export const CLASS_NONE_HINT = "Manna 依文章決定難度";
export const CLASS_HINT = "Manna 會照這個班級的程度和你寫的班級描述設計";

/** 年級／程度 (#568): asked while no class is chosen, remembered on this browser. The level is CEFR
 * (#631); the API reads it back from the line below (`api/src/cefr.rs`). */
export const GRADES = ["高一", "高二", "高三", "高職一", "高職二", "高職三"] as const;
export const LEVELS = ["A1", "A2", "B1", "B2", "C1", "C2"] as const;
export type Grade = (typeof GRADES)[number];
export type Level = (typeof LEVELS)[number];
export interface StudentLevel {
  grade: Grade | null;
  level: Level | null;
}
export const NO_LEVEL: StudentLevel = { grade: null, level: null };
export const GRADE_LABEL = "年級";
export const LEVEL_LABEL = "程度";
export const LEVEL_UNSET = "不指定";
export const LEVEL_HINT = "程度用 CEFR 分級，A1 最淺，C2 最深。Manna 會照這個年級和程度出題；選了班級就改用班級的設定。";

/** The row's value: 「高職一・CEFR A2」, or 不指定. */
export function levelValue(s: StudentLevel): string {
  const parts = [s.grade, s.level ? `CEFR ${s.level}` : null].filter(Boolean);
  return parts.length > 0 ? parts.join("・") : LEVEL_UNSET;
}

/** The line put before the teacher's request (empty when nothing is chosen). */
export function levelLine(s: StudentLevel): string {
  if (s.grade && s.level) return `學生：${s.grade}，英語程度 CEFR ${s.level}。`;
  if (s.grade) return `學生：${s.grade}。`;
  if (s.level) return `學生的英語程度 CEFR ${s.level}。`;
  return "";
}

/** 年級／程度 as chosen last time on this browser. */
export function lastLevel(): StudentLevel {
  try {
    const raw = JSON.parse(readStored(START_LEVEL_KEY) ?? "null") as Partial<StudentLevel> | null;
    return {
      grade: GRADES.find((g) => g === raw?.grade) ?? null,
      level: LEVELS.find((l) => l === raw?.level) ?? null,
    };
  } catch {
    return NO_LEVEL;
  }
}

export function rememberLevel(s: StudentLevel): void {
  writeStored(START_LEVEL_KEY, s.grade || s.level ? JSON.stringify(s) : null);
}
export const AUTO = "自動";
export const COUNT_AUTO_HINT: Record<ReadingMode, string> = {
  during: "依段落決定，不含暖身和 Exit ticket",
  after: "8 題",
};
/** The usual 題數 offered as options; any other goes in 自己填. */
export const COUNT_CHOICES = [5, 8, 10, 12, 15] as const;
export const COUNT_OWN = "自己填";
export const COUNT_OWN_LABEL = "題數（3–30）";
export const countValue = (n: number): string => `${n} 題`;
export const BLOOM_AUTO_HINT = "Manna 依文章和題數決定";
/** Under the Bloom options: the total the shares are worked out from. */
export const bloomTotalLine = (total: number, auto: boolean): string =>
  auto ? `依 ${total} 題分配（題數是「自動」時用 ${total} 題）。` : `依 ${total} 題分配。`;
export const FORMATS_AUTO_HINT = "Manna 依文章選合適的題型";
export const FORMATS_DONE = "好了";
export const UNIT_NONE = "不選";

/** The chat window's first question; the four tiles under it are the only way to answer it. */
export const HOME_Q = "今天想準備什麼？";
export const COMPOSER_HINT = "Enter 送出，Shift＋Enter 換行";
/** Under the composer before the last step: what is typed now is sent with 開始產生. */
export const COMPOSER_KEPT_HINT = "先寫下來也可以，最後按「開始產生」時一起送出";

/** The labels of the answered rows above the card. */
export const ROW_SAMPLE = "範本";
export const ROW_ARTICLE = "文章";
export const ROW_ARTICLE_MIMIC = "課文";
export const ROW_SHEET = "這份檔案";
export const ROW_LONG = "段落";
export const ROW_MODE = "學生什麼時候做";
export const ROW_KIND = "種類";
export const ROW_WORDS = "要教的字";
export const ROW_TOOL = "要做什麼";

/** Above the article options when the card was opened with 「改」 and a material is already there. */
export const currentChoiceLine = (title: string): string => `現在用的是：${title}`;

/** The request box's placeholders, as the home composer had them. */
export const QUICK_PLACEHOLDER = "例如：多一點需要推論的題目";
export const VOCAB_PLACEHOLDER = "例如：例句多用校園生活的情境";
export const MIMIC_PLACEHOLDER = "例如：照這份的樣式，題目少一點、加一題寫作";
