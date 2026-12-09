import { Tabs } from "../Tabs";

/** The pane's own content (課文 or 學習單), the worksheet's 搭配資源, and the draft's SIOP check. */
export type SideView = "main" | "resources" | "check";

const SIDE_LABEL: Record<Exclude<SideView, "main">, string> = { resources: "搭配資源", check: "SIOP 檢核" };

/**
 * 「課文」｜「SIOP 檢核」 (the worksheet page) and 「學習單」｜「搭配資源」｜「SIOP 檢核」 (beside the
 * conversation, #345): the tab row of a pane that can show more than its own content. `views` are
 * the tabs after the first, in order; the pane puts `sidePanelProps` on the content it switches
 * between.
 */
export function SideTabs({
  ids,
  mainLabel,
  views,
  view,
  mounted,
  onChange,
}: {
  /** From `useId`, shared with `sidePanelProps`. */
  ids: string;
  mainLabel: string;
  views: ReadonlyArray<Exclude<SideView, "main">>;
  view: SideView;
  /** The panels already in the page: one is mounted the first time it is opened, and only then
   * may its tab point at it (`aria-controls` must name an element that exists). */
  mounted: ReadonlySet<SideView>;
  onChange: (view: SideView) => void;
}) {
  const tabs: Array<readonly [SideView, string]> = [["main", mainLabel], ...views.map((v) => [v, SIDE_LABEL[v]] as const)];
  return (
    <Tabs
      label="要看的內容"
      tabs={tabs}
      current={view}
      idPrefix={ids}
      panelId={(key) => (key === "main" || mounted.has(key) ? `${ids}-panel-${key}` : undefined)}
      className="lib-tabs draft-check-tabs"
      onChange={onChange}
    />
  );
}

/** The id of the tab of `view`, to give it focus. */
export function sideTabId(ids: string, view: SideView) {
  return `${ids}-tab-${view}`;
}

/** The id the tab of `view` controls, for the pane's content. */
export function sidePanelProps(ids: string, view: SideView) {
  return { id: `${ids}-panel-${view}`, role: "tabpanel", "aria-labelledby": sideTabId(ids, view) } as const;
}
