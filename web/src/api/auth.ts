import type {
  AppConfig,
  AuthConfig,
  GoogleFinishResponse,
  GoogleRegisterRequest,
  LoginResponse,
  OkResponse,
  Teacher,
} from "./types";
import { get, request } from "./http";

export const authApi = {
  // 公開
  config: () => get<AppConfig>("/config"),
  /** Whether Google sign-in and registration are open (no sign-in needed). */
  authConfig: () => request<AuthConfig>("GET", "/auth/config", { token: null, skipAuthHandler: true }),
  /** After Google's redirect: the ticket is an HttpOnly cookie the browser sends by itself. */
  googleFinish: () =>
    request<GoogleFinishResponse>("POST", "/auth/google/finish", { json: {}, token: null, skipAuthHandler: true }),
  googleRegister: (body: GoogleRegisterRequest) =>
    request<LoginResponse>("POST", "/auth/google/register", { json: body, token: null, skipAuthHandler: true }),
  logout: () => request<OkResponse>("POST", "/auth/logout", { json: {}, skipAuthHandler: true }),
  // 教師
  me: () => get<Teacher>("/me"),
};
