import { Tabs } from "../Tabs";

export type SideView = "main" | "check";

/**
 * 「課文」｜「SIOP 檢核」 (the worksheet page) and 「學習單」｜「SIOP 檢核」 (beside the conversation):
 * the tab row of a pane that can show the check of the draft the worksheet came from. The pane
 * puts `sidePanelProps` on the content it switches between.
 */
export function SideTabs({
  ids,
  mainLabel,
  view,
  onChange,
}: {
  /** From `useId`, shared with `sidePanelProps`. */
  ids: string;
  mainLabel: string;
  view: SideView;
  onChange: (view: SideView) => void;
}) {
  return (
    <Tabs
      label="要看的內容"
      tabs={[["main", mainLabel], ["check", "SIOP 檢核"]] as const}
      current={view}
      idPrefix={ids}
      panelId={(key) => `${ids}-panel-${key}`}
      className="lib-tabs draft-check-tabs"
      onChange={onChange}
    />
  );
}

/** The id the tab of `view` controls, for the pane's content. */
export function sidePanelProps(ids: string, view: SideView) {
  return { id: `${ids}-panel-${view}`, role: "tabpanel", "aria-labelledby": `${ids}-tab-${view}` } as const;
}
