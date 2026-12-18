import type { Role, SchoolTrack } from "./auth";
import type { MaterialCard, TemplateCard } from "./materials";

/** `GET/PUT /api/admin/ai-daily-limit`: model calls per 教師 account per day (Taiwan time). */
export interface AiDailyLimit {
  /** 0 = no limit */
  limit: number;
  /** the limit while the PI has set none */
  default: number;
  /** teachers held back by the limit today */
  reached_today: number;
}

export interface AdminSettings {
  route_choice_enabled: boolean;
  /** 開放註冊（Google）；舊伺服器沒有這個欄位 */
  registration_open?: boolean;
}

/** 後台管理 → 文字模型：一組正在使用（或預設）的設定 */
export interface AiModelValue {
  provider: string;
  model: string;
  effort: string;
  timeout_secs: number;
  /** 會先思考再回答的模型（例如 Kimi-K3）；每次呼叫會多留思考空間，避免輸出被截斷 */
  thinking: boolean;
}

export interface AiModelProvider {
  id: "openai" | "openai_compatible";
  label: string;
  /** 環境有設定這個來源的金鑰或位址才能選 */
  available: boolean;
  /** 建議的模型名稱（含環境變數預設的那個） */
  models: string[];
  /** 可以選推理強度（OpenAI）或思考程度（國網中心） */
  uses_effort: boolean;
  /** 這個來源可選的推理強度／思考程度；國網中心多一個 default（模型預設，不送出） */
  efforts: string[];
  /** 這個來源可以勾選「推理型模型」（只有國網中心） */
  uses_thinking: boolean;
  /** 選到這些模型時預設勾選「推理型模型」 */
  thinking_models: string[];
}

/** `GET /api/admin/ai-traffic`: queue state now, the last hour, and a seven-day trend. */
export interface AiTraffic {
  now: {
    max_running: number;
    running: number;
    queued: number;
    oldest_wait_secs: number;
    queue_enabled: boolean;
    /** Seconds until model calls resume after a quota error; null when not blocked. */
    quota_blocked_secs: number | null;
    /** 正在冷卻的額度：`openai`（整個 OpenAI 帳號）或 `openai_compatible:<模型>` */
    quota_blocked?: { key: string; secs: number }[];
  };
  last_hour: {
    jobs: { done: number; failed: number; cancelled: number };
    wait_secs: { p50: number; p95: number };
    run_secs: Record<string, { p50: number; p95: number }>;
    calls: number;
    errors: number;
    rate_limited: number;
    quota: number;
    overloaded: number;
    tokens: { prompt: number; cached: number; completion: number; reasoning: number };
    latency_ms: { p50: number; p95: number };
  };
  last_7_days: {
    date: string;
    calls: number;
    jobs: number;
    prompt_tokens: number;
    cached_tokens: number;
    completion_tokens: number;
  }[];
}

export interface AiModelSettings {
  active: AiModelValue;
  /** env = 環境變數預設；admin = 主持人在後台設定 */
  source: "env" | "admin";
  changed_by: string | null;
  changed_at: string | null;
  env_default: AiModelValue;
  providers: AiModelProvider[];
  efforts: string[];
  timeout_range: { min: number; max: number };
  /** 只有儲存成功的回應才有：測試呼叫花的毫秒數 */
  test_latency_ms?: number;
}

export interface AiModelRequest {
  provider: string;
  model: string;
  effort?: string;
  /** 只有 openai_compatible 有意義；沒帶就用模型名稱的預設值 */
  thinking?: boolean;
  timeout_secs: number;
}

/** 模型盲測 (#615)：一輪裡被比較的一個模型。 */
export interface BlindRoundModel {
  id: number;
  provider: string;
  model: string;
  settings: AiModelValue;
  weight: number;
  /** 已停用（不再分到新的對話）是這個時間；還在比較是 null */
  stopped_at: string | null;
  /** 分到這個模型的備課對話數 */
  sessions: number;
  /** 這些對話來自幾位老師 */
  teachers: number;
  test_latency_ms: number | null;
}

/** 一輪模型盲測：名單開始後不能改，只能停用模型或結束這一輪。 */
export interface BlindRound {
  id: number;
  started_at: string;
  ended_at: string | null;
  models: BlindRoundModel[];
}

/** `GET /api/admin/blind-test`：進行中的那一輪（沒有是 null）、建議名單與可填的範圍。 */
export interface BlindTestStatus {
  round: BlindRound | null;
  suggested: { provider: string; model: string; effort: string; thinking: boolean }[];
  weight_range: { min: number; max: number };
  models_range: { min: number; max: number };
}

/** `POST /api/admin/blind-test/tests`：試呼叫的結果（沒有通過時沒有 settings）。 */
export type BlindModelTest =
  | { test_id: number; ok: true; latency_ms: number; settings: AiModelValue }
  | { test_id: number; ok: false; message: string };

/** `POST /api/admin/blind-test/rounds`：開始一輪盲測。 */
export interface StartBlindRound {
  models: { test_id: number; weight: number }[];
}

/** 帳號與角色：一個未刪除的帳號。以研究編號識別；Email 只有主持人看得到。 */
export interface Account {
  id: number;
  research_id: string;
  school_track: SchoolTrack;
  role: Role;
  created_at: string;
  /** 目前登入的主持人自己（不能在這裡變更自己的角色） */
  is_self: boolean;
  /** 已綁定的 Google 帳戶 Email（只有主持人看得到）；沒綁是 null。舊伺服器沒有以下欄位 */
  email?: string | null;
  /** 主持人指定、還沒有人用來登入的 Email */
  assigned_email?: string | null;
  google_linked?: boolean;
  disabled?: boolean;
}

export interface PromptVersion {
  id: number;
  prompt_key: string;
  version_no: number;
  system_text: string;
  user_template: string;
  created_at: string;
  /** 這次改了什麼（選填，最多 200 字） */
  note?: string | null;
  /** 這一版是從哪一版還原的（version_no） */
  restored_from?: number | null;
  /** 儲存的人（研究編號）；初始版本沒有 */
  created_by_research_id?: string | null;
  /** 是目前登入的主持人自己存的 */
  by_me?: boolean;
}

/** One `{{variable}}` the code fills into a prompt. */
export interface PromptVar {
  name: string;
  label: string;
  /** 程式一定會填、而且不能沒有：新版本少了它會被拒絕 */
  required: boolean;
  /** 缺少時程式會自動補在訊息最後 */
  auto: boolean;
}

export interface PromptInfo {
  key: string;
  name_zh: string;
  group: string;
  description: string;
  /** false：程式只讀 system_text，使用者範本可以留空 */
  uses_user_template: boolean;
  vars: PromptVar[];
}

export interface PromptList {
  /** 每個 key 的最新版（含還沒登記的 key） */
  prompts: PromptVersion[];
  groups: string[];
  registry: PromptInfo[];
  /** 可以「試產生」的 key */
  try_keys: string[];
}

export interface CreatePromptRequest {
  prompt_key: string;
  system_text: string;
  user_template: string;
  note?: string;
  restored_from?: number;
}

export interface TrySample {
  /** 英文教材（段落之間空一行） */
  passage: string;
  /** prep_ask：老師的問題 */
  question?: string;
  class_profile?: string;
  /** worksheet_warmup：代替單元的單元想法（CoRe） */
  unit_core?: string;
}

export interface TryCheck {
  name: string;
  passed: boolean;
  detail?: string;
}

/** 試產生的結果：預覽，不會存成版本、也不會給任何老師看到。 */
export interface TryResponse {
  run_id: number;
  preview: true;
  status: "ok" | "disabled" | "timeout" | "refused" | "error";
  message: string | null;
  /** 實際送給模型的訊息 */
  system: string;
  user: string;
  /** 模型的原始 JSON（還沒經過任何檢查或修補） */
  output: unknown;
  checks: TryCheck[];
  notes: string[];
  unknown_variables: string[];
}

export interface SavedPrompt extends PromptVersion {
  /** 存下了，但文字裡有程式不會填的 {{名稱}} */
  unknown_variables: string[];
}

// =============================================================================================
// 教材與範本管理（docs/API.md「Admin APIs」）。限主持人和知識庫管理員。
// =============================================================================================

/** Cards returned by the admin mutation endpoints. */
export type AdminLibraryMaterial = Omit<MaterialCard, "owner_label"> & { owner_label: string };

export type AdminLibraryTemplate = Omit<TemplateCard, "owner_label"> & { owner_label: string };

/** What the admin list adds to a card. */
export interface AdminLibraryRowExtra {
  /** The uploading admin's research id (null if that account is gone). */
  uploaded_by: string | null;
  size_bytes: number;
}

export type AdminLibraryMaterialRow = AdminLibraryMaterial & AdminLibraryRowExtra;

export type AdminLibraryTemplateRow = AdminLibraryTemplate & AdminLibraryRowExtra & {
  error: string | null;
};

/** GET /api/admin/library?kind=materials|templates */
export interface AdminLibraryList<T> {
  items: T[];
  total: number;
  next_cursor: string | null;
}

export interface AdminLibraryQuery {
  q?: string;
  category?: string;
  cursor?: string;
}

/** The multipart fields of an admin upload, besides the file. */
export interface AdminLibraryUploadFields {
  title?: string;
  /** Required for materials; "" for a template means 自動判斷 */
  category?: string;
  tags?: string[];
  source_note?: string;
}

/** PATCH /api/admin/library/:id and /api/admin/library/templates/:id */
export interface AdminLibraryUpdate {
  title?: string;
  category?: string;
  tags?: string[];
}

export interface TryPromptRequest {
  system_text: string;
  user_template: string;
  sample: TrySample;
}
