import { useState } from "react";

/**
 * A list's sort while it can be searched: 「最相關」 (`relevance`) is chosen by itself when the
 * search text becomes non-empty, and the list goes back to its normal order when the search is
 * cleared while still on it. A sort the teacher picks during a search is kept.
 */
export function useSearchSort<S extends string>(q: string, normal: S) {
  const [sort, setSort] = useState<S | "relevance">(normal);
  const [lastQ, setLastQ] = useState(q);
  // Adjusted while rendering (not in an effect), so no request goes out with the stale sort.
  if (q !== lastQ) {
    setLastQ(q);
    if (lastQ === "" && q !== "") setSort("relevance");
    else if (q === "" && sort === "relevance") setSort(normal);
  }
  const searching = q !== "";
  const effective = !searching && sort === "relevance" ? normal : sort;
  return [effective, setSort, searching] as const;
}
