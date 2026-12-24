import { useCallback, useMemo } from "react";
import { api } from "../../api/client";
import type { CommunityQuery } from "../../api/types";
import { useCardPages } from "./useCardPages";

/** Which list: 探索, 我的收藏, or the worksheets of one card (`teacher` is its key, #313). */
export type CommunityListKind = "explore" | "saved" | "teacher";

/** The pages of 探索, 我的收藏 or a card: the first page for a query, and 顯示更多 after it. */
export function useCommunityList(kind: CommunityListKind, query: CommunityQuery, teacher = "") {
  // Kept stable per list, since the list loads again whenever it changes.
  const fetcher = useMemo(
    () =>
      kind === "teacher"
        ? (q: CommunityQuery) => api.community.teacherWorksheets(teacher, q)
        : kind === "explore"
          ? api.community.explore
          : api.community.saved,
    [kind, teacher],
  );
  const { q, sort, output, level } = query;
  const fetchPage = useCallback(
    (offset?: number) => fetcher({ q, sort, output, level, offset }),
    [fetcher, q, sort, output, level],
  );
  return useCardPages(JSON.stringify([kind, teacher, q, sort, output, level]), fetchPage);
}
