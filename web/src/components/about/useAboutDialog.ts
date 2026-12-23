import { useCallback, useState } from "react";
import { loadAboutSeen } from "../../lib/storage";

/**
 * Whether the 「關於蔓娜」 pop-up is open: by itself on a browser that has not seen it, unless
 * `autoAllowed` is false (the page has something to tell first), and whenever `show` is called.
 */
export function useAboutDialog(autoAllowed = true) {
  const [state, setState] = useState<"auto" | "open" | "closed">(() => (loadAboutSeen() ? "closed" : "auto"));
  const show = useCallback(() => setState("open"), []);
  const close = useCallback(() => setState("closed"), []);
  return { open: state === "open" || (state === "auto" && autoAllowed), show, close };
}
