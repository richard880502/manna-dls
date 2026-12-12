import { AboutMe } from "./AboutMe";

/** 關於我: the teacher's own tags, in the sidebar between 社群 and 更多. */
export function AboutMeSlot({ collapsed }: { collapsed: boolean }) {
  // On the icon rail there is no room for chips: 關於我 comes back when the sidebar opens.
  return collapsed ? null : <AboutMe className="side-section" />;
}
