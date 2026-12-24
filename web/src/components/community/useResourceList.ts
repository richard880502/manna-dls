import { useCallback, useMemo, useState } from "react";
import { api } from "../../api/client";
import type { ResourceCard, ResourceQuery } from "../../api/types";
import { useCardPages } from "./useCardPages";
import { toggleSaved } from "./useCardActions";

/**
 * The pages of the resource wall (探索) or of the saved resources (我的收藏), with 顯示更多, and the
 * 收藏 toggle (optimistic, like the worksheet tiles; a 404 takes the card out).
 */
export function useResourceList(kind: "explore" | "saved" | "teacher", query: ResourceQuery, teacher = "") {
  const [busyId, setBusyId] = useState<number | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  // Kept stable per list, since the list loads again whenever it changes.
  const fetcher = useMemo(
    () =>
      kind === "teacher"
        ? (q: ResourceQuery) => api.community.teacherResources(teacher, q)
        : kind === "explore"
          ? api.community.resources.explore
          : api.community.resources.saved,
    [kind, teacher],
  );
  const { q, sort } = query;
  const fetchPage = useCallback((offset?: number) => fetcher({ q, sort, offset }), [fetcher, q, sort]);
  const pages = useCardPages(JSON.stringify([kind, teacher, q, sort]), fetchPage);
  const { patch } = pages;

  const toggleSave = useCallback(
    (card: ResourceCard) => toggleSaved(card, api.community.resources, patch, setBusyId, setActionError),
    [patch],
  );

  return { ...pages, actionError, busyId, toggleSave };
}
