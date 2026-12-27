import type { Teacher } from "../api/types";

type Scope = "local" | "session";

export const TOKEN_STORAGE_KEY = "manna_dls_token";
export const CURRENT_CLASS_STORAGE_KEY = "manna.currentClass";
export const SIDEBAR_KEY = "manna.sidebarCollapsed";
export const CHAT_COLLAPSED_KEY = "manna.prepChatCollapsed";
export const HEAD_OPEN_KEY = "manna.prepHeadOpen";
export const SPLIT_KEY = "manna.prepSplitSheetShare";
export const PANE_WIDTH_KEY = "manna_dls_material_pane_width";
export const MY_WORK_VIEW_KEY = "manna.mywork.view";
export const FIRST_CLASS_SKIPPED_KEY = "manna.firstClassSkipped";
export const REMOTE_KEY = "manna_dls_remote";
/** The newest notification a 「學習單做好了」 pop-up has been decided for, shared by the tabs. */
export const NOTICE_SEEN_KEY = "manna.noticeSeen";
/** The 「關於蔓娜」 pop-up was closed on this browser, so it no longer opens by itself. */
export const ABOUT_SEEN_KEY = "manna.aboutSeen";
/** The teacher and 研究說明 version the home page has asked about in this tab. */
export const RESEARCH_ASKED_KEY = "manna.researchAsked";
/** Who is signed in on this device, and the lessons in progress as it last saw them (offline reopening). */
export const TEACHER_STORAGE_KEY = "manna_dls_teacher";
export const RUN_SNAPSHOT_PREFIX = "manna_dls_run:";
export const INSTALL_HINT_KEY = "manna.installHintDismissed";
export const QUEUE_PREFIX = "manna_dls_record_queue:";
export const DRAFT_PREFIX = "manna:home-draft:";
export const ORIGIN_PREFIX = "manna:prep-origin:";
/** The sidebar counts (per teacher id) as this tab last saw them, shown while /api/home is read again. */
export const NAV_COUNTS_PREFIX = "manna.navCounts:";
export const WORD_COUNT_KEY = "manna.wordCount";
export const START_LAST_MODE_KEY = "manna.start.lastMode";
export const START_LEVEL_KEY = "manna.start.level";
export const DRAFT_EDIT_PREFIX = "manna.draftReview.edit:";
/** Blocks being edited on a draft review: one entry per review and the version they started from. */
export const draftEditKey = (reviewId: number, version: number) => `${DRAFT_EDIT_PREFIX}${reviewId}:${version}`;
export const stageStorageKey = (lessonId: number) => `manna.lesson.${lessonId}.stage`;

function storage(scope: Scope): Storage {
  return scope === "session" ? window.sessionStorage : window.localStorage;
}

export function readStored(key: string, scope: Scope = "local", unavailable: string | null = null): string | null {
  try {
    return storage(scope).getItem(key);
  } catch {
    return unavailable;
  }
}

export function writeStored(key: string, value: string | null, scope: Scope = "local"): boolean {
  try {
    if (value === null) storage(scope).removeItem(key);
    else storage(scope).setItem(key, value);
    return true;
  } catch {
    return false;
  }
}

/** The keys starting with `prefix`; none while storage is blocked. */
export function storedKeys(prefix: string): string[] {
  try {
    const keys: string[] = [];
    for (let i = 0; i < window.localStorage.length; i++) {
      const key = window.localStorage.key(i);
      if (key?.startsWith(prefix)) keys.push(key);
    }
    return keys;
  } catch {
    return [];
  }
}

/** Removes every entry whose key starts with `prefix`, except `keep`. */
export function removeStoredWithPrefix(prefix: string, keep?: string): void {
  for (const key of storedKeys(prefix)) if (key !== keep) writeStored(key, null);
}

export function readJson(key: string, scope: Scope = "local", fallback: unknown = null): unknown {
  const raw = readStored(key, scope);
  if (!raw) return fallback;
  try {
    return JSON.parse(raw);
  } catch {
    return fallback;
  }
}

export function writeJson(key: string, value: unknown, scope: Scope = "local"): boolean {
  try {
    const encoded = JSON.stringify(value);
    return encoded !== undefined && writeStored(key, encoded, scope);
  } catch {
    return false;
  }
}

export function readFlag(key: string, scope: Scope = "local"): boolean | null {
  const value = readStored(key, scope);
  return value === "1" ? true : value === "0" ? false : null;
}

// The session and active class are remembered in memory if the browser blocks storage.
let memoryToken: string | null = null;
let memoryClass: number | null = null;

export function loadToken(): string | null {
  return readStored(TOKEN_STORAGE_KEY, "local", memoryToken);
}

export function saveToken(token: string): void {
  memoryToken = token;
  writeStored(TOKEN_STORAGE_KEY, token);
  forgetAccountCopies();
}

export function clearToken(): void {
  memoryToken = null;
  writeStored(TOKEN_STORAGE_KEY, null);
  forgetAccountCopies();
}

/**
 * Drops the copies kept for offline use when the account on this device changes. Bookmarks still
 * waiting to be uploaded stay: they are never thrown away, and the server checks whose they are.
 */
function forgetAccountCopies(): void {
  writeStored(TEACHER_STORAGE_KEY, null);
  removeStoredWithPrefix(RUN_SNAPSHOT_PREFIX);
}

export function loadTeacher(): Teacher | null {
  const value = readJson(TEACHER_STORAGE_KEY) as Partial<Teacher> | null;
  return value && typeof value.id === "number" && typeof value.role === "string" && Array.isArray(value.capabilities)
    ? (value as Teacher)
    : null;
}

export function saveTeacher(teacher: Teacher): void {
  writeJson(TEACHER_STORAGE_KEY, teacher);
}

/** The current class belongs to the tab, so two tabs can work with different classes. */
export function loadCurrentClass(): number | null {
  const raw = readStored(CURRENT_CLASS_STORAGE_KEY, "session", memoryClass === null ? null : String(memoryClass));
  const id = raw === null ? NaN : Number(raw);
  return Number.isInteger(id) && id > 0 ? id : null;
}

export function saveCurrentClass(classId: number | null): void {
  memoryClass = classId;
  writeStored(CURRENT_CLASS_STORAGE_KEY, classId === null ? null : String(classId), "session");
}

// Set only when the mark cannot be written, so the pop-up does not return within the same visit.
let memoryAboutSeen = false;

export function loadAboutSeen(): boolean {
  return memoryAboutSeen || readFlag(ABOUT_SEEN_KEY) === true;
}

export function saveAboutSeen(): void {
  if (!writeStored(ABOUT_SEEN_KEY, "1")) memoryAboutSeen = true;
}

/** How many words Manna picks from the article; 8 when nothing valid was kept. */
export function loadWordCount(): number {
  const raw = readStored(WORD_COUNT_KEY);
  const count = raw === null ? NaN : Number(raw);
  return Number.isInteger(count) && count >= 1 && count <= 30 ? count : 8;
}

export function saveWordCount(count: number): void {
  writeStored(WORD_COUNT_KEY, String(count));
}

/** What the teacher chose herself: true (folded), false (open), or null (never chose). */
export function loadSidebarPreference(): boolean | null {
  return readFlag(SIDEBAR_KEY);
}

export function saveSidebarCollapsed(collapsed: boolean): void {
  writeStored(SIDEBAR_KEY, collapsed ? "1" : "0");
}
