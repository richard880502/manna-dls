// The research dashboard's pure helpers: where the PI is (and how the address says it), the
// worksheet table's sorting and search, and the 製作歷程 grouped by day. No DOM, so tested alone.
import type { Consent, Entry, Teacher, Worksheet } from "./client";

export type View = "list" | "graph" | "models" | "explanations";
export type Section = "worksheets" | "core";

/** Where the PI is: the overview, a teacher, or one of their worksheets, as a list or a graph. */
export interface Place {
  teacher: number | null;
  worksheet: number | null;
  view: View;
  /** A teacher's worksheets or their CoRe records (a teacher's list only). */
  section: Section;
}

/** The views the address names; the list is the default and is left out. */
const NAMED_VIEWS: readonly View[] = ["graph", "models", "explanations"];

const id = (value: string | null): number | null => {
  if (value === null || !/^[1-9]\d{0,15}$/.test(value)) return null;
  const number = Number(value);
  return Number.isSafeInteger(number) ? number : null;
};

/** The place an address's query names (`?teacher=7&worksheet=21&view=graph&section=core`);
 *  anything it does not understand is left at the overview's default. */
export function readPlace(search: string): Place {
  const query = new URLSearchParams(search);
  const teacher = id(query.get("teacher"));
  const worksheet = id(query.get("worksheet"));
  return {
    teacher,
    worksheet,
    view: NAMED_VIEWS.find((view) => view === query.get("view")) ?? "list",
    section: teacher !== null && worksheet === null && query.get("section") === "core" ? "core" : "worksheets",
  };
}

/** The query for a place: empty for the overview's list, and only what differs from the default. */
export function placeSearch(place: Place): string {
  const query = new URLSearchParams();
  if (place.teacher !== null) query.set("teacher", String(place.teacher));
  if (place.worksheet !== null) query.set("worksheet", String(place.worksheet));
  if (place.view !== "list") query.set("view", place.view);
  if (place.teacher !== null && place.worksheet === null && place.section === "core") query.set("section", "core");
  const text = query.toString();
  return text ? `?${text}` : "";
}

/** A teacher's years of teaching in a few words, for the teacher list. */
export function experienceShort(teacher: Teacher): string {
  if (typeof teacher.experience_years === "number") return `年資 ${teacher.experience_years} 年`;
  return teacher.experience_legacy ? "年資未補填" : "年資未填";
}

/** #287: years of teaching as the export has it (start year, groupings), or what P1 still holds. */
export function experienceFull(teacher: Teacher): string {
  if (typeof teacher.experience_years === "number") {
    const gap = teacher.teaching_break_years ? `，離開 ${teacher.teaching_break_years} 年` : "";
    return `${teacher.teaching_start_year} 學年度起${gap} · 年資 ${teacher.experience_years} 年`
      + ` · TALIS ${teacher.exp_talis} · VITAE ${teacher.exp_vitae} · ${teacher.exp_10yr}`;
  }
  return teacher.experience_legacy ? `年資未補填（舊答案 ${teacher.experience_legacy} 年）` : "年資未填";
}

/** #710: a teacher's answer on research use, for their page; null from a server that does not send it. */
export function consentText(teacher: Teacher): string | null {
  if (!teacher.consent) return null;
  if (teacher.consent === "pending") return "還沒回答";
  const day = teacher.consent_at ? `，${dayOf(teacher.consent_at).replaceAll("-", "/")}` : "";
  return `${teacher.consent === "agreed" ? "同意" : "不同意"}（第 ${teacher.consent_version} 版${day}）`;
}

/** #710: why a teacher's records cannot be downloaded, or null when they can. */
export function downloadRefusal(exportable: boolean | undefined, consent?: Consent): string | null {
  if (exportable !== false) return null;
  if (consent === "pending") return "這位老師還沒有回答是否同意研究使用，所以不能下載。";
  if (consent === "declined") return "這位老師沒有同意把資料用於研究，所以不能下載。";
  return "這位老師沒有同意研究使用，或還沒有回答，所以不能下載。";
}

/** Whether a teacher's research ID contains the search text (case and surrounding spaces ignored). */
export const teacherMatches = (teacher: Teacher, query: string): boolean =>
  teacher.research_id.toLowerCase().includes(query.trim().toLowerCase());

export type SortKey = "title" | "created" | "versions" | "models";
export interface Sort { key: SortKey; descending: boolean }
/** Newest first, as the server lists them. */
export const DEFAULT_SORT: Sort = { key: "created", descending: true };
/** The direction a column sorts in when first clicked: titles A to Z, the rest largest first. */
export const FIRST_DIRECTION: Record<SortKey, boolean> = { title: false, created: true, versions: true, models: true };

/** The next sort after clicking a column: the same column flips, another starts its own way. */
export const nextSort = (current: Sort, key: SortKey): Sort =>
  current.key === key ? { key, descending: !current.descending } : { key, descending: FIRST_DIRECTION[key] };

const collator = new Intl.Collator("zh-Hant", { numeric: true, sensitivity: "base" });

/** The worksheets whose title contains the search text, in the chosen order (ties newest first). */
export function worksheetRows(list: Worksheet[], query: string, sort: Sort): Worksheet[] {
  const text = query.trim().toLowerCase();
  const rows = text ? list.filter((sheet) => sheet.title.toLowerCase().includes(text)) : [...list];
  const newest = (a: Worksheet, b: Worksheet) => Date.parse(b.created_at) - Date.parse(a.created_at) || b.id - a.id;
  const by = (a: Worksheet, b: Worksheet): number => {
    switch (sort.key) {
      case "title": return collator.compare(a.title || "", b.title || "");
      case "created": return Date.parse(a.created_at) - Date.parse(b.created_at) || a.id - b.id;
      case "versions": return a.version_count - b.version_count;
      case "models": return a.model_count + a.estimated_model_count - (b.model_count + b.estimated_model_count);
    }
  };
  return rows.sort((a, b) => (sort.descending ? -by(a, b) : by(a, b)) || newest(a, b));
}

const DAY = new Intl.DateTimeFormat("sv-SE", { timeZone: "Asia/Taipei" });
const WEEKDAY = new Intl.DateTimeFormat("zh-TW", { timeZone: "Asia/Taipei", weekday: "short" });
const TIME = new Intl.DateTimeFormat("en-GB", {
  timeZone: "Asia/Taipei", hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23",
});
const MINUTE = new Intl.DateTimeFormat("en-GB", {
  timeZone: "Asia/Taipei", hour: "2-digit", minute: "2-digit", hourCycle: "h23",
});

/** `2026-10-01` in Taiwan time. */
export const dayOf = (at: string): string => DAY.format(new Date(at));
/** `2026-10-01（週四）`. */
export const dayLabel = (at: string): string => `${dayOf(at)}（${WEEKDAY.format(new Date(at))}）`;
/** `09:28:05` in Taiwan time. */
export const timeOf = (at: string): string => TIME.format(new Date(at));
/** `2026-10-01 09:28` in Taiwan time: the worksheet table's dates. */
export const dateTimeOf = (at: string): string => `${dayOf(at)} ${MINUTE.format(new Date(at))}`;

/** A length of time in words: `45 秒`, `7 分`, `2 小時 5 分`, `3 天 4 小時`. */
export function duration(ms: number): string {
  const seconds = Math.max(0, Math.round(ms / 1000));
  if (seconds < 60) return `${seconds} 秒`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} 分`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return minutes % 60 ? `${hours} 小時 ${minutes % 60} 分` : `${hours} 小時`;
  const days = Math.floor(hours / 24);
  return hours % 24 ? `${days} 天 ${hours % 24} 小時` : `${days} 天`;
}

export interface TimelineRow {
  entry: Entry;
  /** Milliseconds since the row before it (in the rows shown); null for the first. */
  gap: number | null;
}
export interface TimelineDay { day: string; label: string; rows: TimelineRow[] }

/** The entries in time order, grouped by Taiwan day, each with the time since the one before. */
export function timelineDays(entries: Entry[]): TimelineDay[] {
  const ordered = [...entries].sort((a, b) => Date.parse(a.created_at) - Date.parse(b.created_at));
  const days: TimelineDay[] = [];
  let previous: number | null = null;
  for (const entry of ordered) {
    const at = Date.parse(entry.created_at);
    const day = dayOf(entry.created_at);
    let group = days.at(-1);
    if (!group || group.day !== day) {
      group = { day, label: dayLabel(entry.created_at), rows: [] };
      days.push(group);
    }
    group.rows.push({ entry, gap: previous === null ? null : at - previous });
    previous = at;
  }
  return days;
}

/** How many entries of each kind, in the order the kinds first appear. */
export function kindCounts(entries: Entry[]): [string, number][] {
  const counts = new Map<string, number>();
  for (const entry of entries) counts.set(entry.kind, (counts.get(entry.kind) ?? 0) + 1);
  return [...counts];
}

/** From the first entry to the last, in milliseconds (0 for fewer than two). */
export function timelineSpan(entries: Entry[]): number {
  if (entries.length < 2) return 0;
  const times = entries.map((entry) => Date.parse(entry.created_at));
  return Math.max(...times) - Math.min(...times);
}

const textOf = (value: unknown): string => typeof value === "string" ? value.trim() : "";
const recordsOf = (value: unknown): Record<string, unknown>[] =>
  Array.isArray(value) ? value.filter((item): item is Record<string, unknown> => typeof item === "object" && item !== null) : [];

/** #713: a stored 大題 as lines to read and compare: title, instructions, words, supports, questions
 *  with their choices and answers, and 教師備註. The whole record is in the JSONL download. */
export function blockText(block: Record<string, unknown> | null): string {
  if (!block) return "";
  const words = recordsOf(block.vocabulary).map((word) => textOf(word.word)).filter(Boolean);
  const supports = recordsOf(block.scaffolds).map((support) => {
    const steps = Array.isArray(support.steps) ? support.steps.map(textOf).filter(Boolean) : [];
    return `${textOf(support.heading) || textOf(support.kind)}：${[textOf(support.content), ...steps].filter(Boolean).join("／")}`;
  });
  const questions = recordsOf(block.items).flatMap((item, index) => {
    const options = Array.isArray(item.options) ? item.options.map(textOf).filter(Boolean) : [];
    return [
      `${index + 1}. ${textOf(item.prompt)}`,
      ...options.map((option) => `   - ${option}`),
      ...(textOf(item.hint) ? [`   提示：${textOf(item.hint)}`] : []),
      ...(textOf(item.frame) ? [`   句型框架：${textOf(item.frame)}`] : []),
      ...(textOf(item.answer) ? [`   答案：${textOf(item.answer)}`] : []),
    ];
  });
  return [
    block.enabled === false ? "（這一大題已關閉，不會印出來）" : "",
    textOf(block.title), textOf(block.instructions),
    words.length ? `字詞：${words.join("、")}` : "",
    ...supports, ...questions,
    textOf(block.teacher_notes) ? `教師備註：${textOf(block.teacher_notes)}` : "",
  ].filter(Boolean).join("\n");
}
