import type { ResearchConsentDecision } from "./researchConsent";

export type SchoolTrack = "general" | "vocational" | "comprehensive";

/** kb_manager（知識庫管理員）管理課綱條目與詞彙表，沒有主持人的其他權限。 */
export type Role = "teacher" | "pi" | "kb_manager" | "ra" | "rater" | "engineer";

/** 角色擁有的權限（GET /api/me 的 capabilities）。 */
export type Capability = "administer" | "manage_knowledge" | "use_materials";

export interface Teacher {
  id: number;
  research_id: string;
  school_track: SchoolTrack;
  role: Role;
  /** 稱呼：老師自己輸入、只給她自己看（問候語和帳號選單）；沒設定是 null（舊版存在裝置上的帳號資料沒有這一欄）。 */
  display_name?: string | null;
  /** 公開名稱：用它分享時，其他老師看到的名字，也是名片上的名字；沒設定是 null（舊的裝置資料沒有這一欄）。 */
  public_name?: string | null;
  /** 大頭貼：選的預設圖案代號（沒選是 null） */
  avatar_preset?: string | null;
  /** 大頭貼：上傳的圖的版本（沒上傳是 null）；有上傳時以它為準 */
  avatar_image?: string | null;
  /** 由登入及 /me 端點提供。 */
  capabilities: Capability[];
}

// ---- Request / response shapes for endpoints ----

export interface AppConfig {
  demo_mode: boolean;
  ai_enabled: boolean;
  route_choice_enabled: boolean;
  /** 教材庫能不能上傳檔案（後端有設定儲存空間）；貼上文字不受影響 */
  uploads_enabled?: boolean;
  /** 社群（主持人的研究開關，預設關）；關閉時網頁不顯示任何與分享有關的東西 */
  community_enabled: boolean;
  /** 說明文字、連結、圖片與資源分享（第二個研究開關）；社群關閉時伺服器一定回 false，舊伺服器沒有這個欄位 */
  community_resources_enabled?: boolean;
}

export interface LoginResponse {
  token: string;
  teacher: Teacher;
}

/** `GET /api/auth/config` (no sign-in): what the login page offers. */
export interface AuthConfig {
  /** Google sign-in is configured on the server. */
  google: boolean;
  /** 開放註冊: a new Google account may create its own account. */
  registration_open: boolean;
}

/** `POST /api/auth/google/finish`: signed in, or a new Google account that still has to register. */
export type GoogleFinishResponse = LoginResponse | { needs_registration: true };

/** `POST /api/auth/google/register`. */
export interface GoogleRegisterRequest {
  school_track: SchoolTrack;
  /** 稱呼，選填（最多 20 字） */
  display_name?: string;
  /** 公開名稱，選填（最多 20 字，只能是文字）：分享時其他老師看到的名字 */
  public_name?: string;
  /** 同意的服務條款是哪一版（必填） */
  terms_version: string;
  /** 有沒有勾選研究同意；畫面上沒有這一項（還沒發布研究說明）就不送 */
  research_consent?: ResearchConsentDecision;
}

export interface OkResponse {
  ok: true;
}

export type ApiErrorCode =
  | "bad_request"
  | "unauthorized"
  | "forbidden"
  | "not_found"
  | "conflict"
  | "internal";

export interface ApiErrorBody {
  error: { code: ApiErrorCode; message: string };
}

/** 大頭貼：平台的預設圖案（`preset` 是圖案代號），或老師上傳的圖（`image` 是版本，換圖就變）。 */
export type Avatar = { preset: string } | { image: string };
