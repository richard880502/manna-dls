import type { SiopCheck } from "./types";
import { get, post } from "./http";

export const siopApi = {
  /** 這一輪最新的 SIOP 自我檢核（檢核中時輪詢）；還沒有 → 404 */
  getSiopCheck: (id: number, turnId: number) => get<SiopCheck>(`/prep-sessions/${id}/turns/${turnId}/siop-check`),
  /** 202：再檢核一次；這一輪沒有完成或檢核還在跑 → 409 */
  rerunSiopCheck: (id: number, turnId: number) =>
    post<SiopCheck>(`/prep-sessions/${id}/turns/${turnId}/siop-check`, {}),
};
