import type { Home, SetupState } from "./types";
import { get, put, request } from "./http";

export const homeApi = {
  home: () => get<Home>("/home"),
  /** 首頁「完成設定」（#313 B）：哪些還沒設定，以及「不用了」 */
  setup: () => get<SetupState>("/me/setup"),
  setSetupDismissed: (dismissed: boolean) => put<SetupState>("/me/setup", { dismissed }),
  recordWorksheetActivity: (token: string, start: number, end: number) =>
    request<null>("POST", "/home-stats/worksheet-activity", {
      token,
      skipAuthHandler: true,
      keepalive: true,
      json: { started_at: new Date(start).toISOString(), ended_at: new Date(end).toISOString() },
    }),
};
