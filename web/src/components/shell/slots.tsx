import { NotificationBell } from "./NotificationBell";

// Places of the shell that other features fill. Each is its own small component so a feature adds
// its piece in one file without touching the shell's layout:
//   - NotificationSlot (the bell, top bar, right side)       -> NotificationBell (#259 PR4)
//   - SearchSlot       (the search entry, top of the sidebar) -> search (#259 PR5)
//   - AboutMeSlot      (關於我 tags, in the sidebar)          -> about-me tags (#259 PR5)
// The slots not filled yet render nothing.

/** The notification bell: it sits first (leftmost) in the top bar's tools, before the settings gear. */
export function NotificationSlot() {
  return <NotificationBell />;
}

/** The search entry under the sidebar's wordmark (⌘K). `collapsed`: the sidebar is folded to icons. */
export function SearchSlot({ collapsed: _collapsed }: { collapsed: boolean }) {
  return null;
}

/** 關於我: the teacher's own tags, in the sidebar between 社群 and 更多. */
export function AboutMeSlot({ collapsed: _collapsed }: { collapsed: boolean }) {
  return null;
}
