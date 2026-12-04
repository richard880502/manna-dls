import { useOutletContext } from "react-router";
import type { Home } from "../../api/types";

/** `GET /api/home` as the shell loaded it: the sidebar's counts and the home page share one read. */
export interface HomeLoad {
  data: Home | null;
  error: string | null;
  reload: () => void;
}

interface WithHome {
  home?: HomeLoad;
}

/** The shell's read of the home data (null outside the shell). */
export function useShellHome(): HomeLoad | null {
  return useOutletContext<WithHome | null>()?.home ?? null;
}
