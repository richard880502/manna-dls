import { AboutMe } from "./AboutMe";
import { NotificationBell } from "./NotificationBell";
import { SearchPalette } from "./SearchPalette";

// Places of the shell that other features fill. Each is its own small component so a feature adds
// its piece in one file without touching the shell's layout:
//   - NotificationSlot (the bell, top bar, right side)       -> NotificationBell (#259 PR4)
//   - SearchSlot       (the search entry, top of the sidebar) -> search (#259 PR5)
//   - AboutMeSlot      (關於我 tags, in the sidebar)          -> about-me tags (#259 PR5)
// All three are filled in: the bell (#259 PR4), search and 關於我 (#259 PR5).

/** The notification bell: it sits first (leftmost) in the top bar's tools, before the settings gear. */
export function NotificationSlot() {
  return <NotificationBell />;
}

/** The search entry under the sidebar's wordmark (⌘K). `collapsed`: the sidebar is folded to icons. */
export function SearchSlot({ collapsed }: { collapsed: boolean }) {
  return <SearchPalette compact={collapsed} />;
}

/** 關於我: the teacher's own tags, in the sidebar between 社群 and 更多. */
export function AboutMeSlot({ collapsed }: { collapsed: boolean }) {
  // On the icon rail there is no room for chips: 關於我 comes back when the sidebar opens.
  return collapsed ? null : <AboutMe className="side-section" />;
}
