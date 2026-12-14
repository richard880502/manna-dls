import { useId, useState } from "react";
import { Navigate, useSearchParams } from "react-router";
import { Loading } from "../components/common";
import { BasketBar } from "../components/community/Basket";
import { BrowseTab } from "../components/community/BrowseTab";
import { COMMUNITY_TABS, type CommunityTab } from "../components/community/labels";
import { MineTab } from "../components/community/MineTab";
import { ResourceDialog } from "../components/community/ResourceDialog";
import { ResourceTab } from "../components/community/ResourceTab";
import { Tabs } from "../components/Tabs";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";

const tabFromParam = (value: string | null): CommunityTab =>
  COMMUNITY_TABS.find(([key]) => key === value)?.[0] ?? "explore";

/** What 探索 and 我的收藏 show: 學習單 (the default, no parameter) or 資源 (`?kind=resources`). */
type WallKind = "worksheets" | "resources";
const WALL_KINDS: ReadonlyArray<readonly [WallKind, string]> = [
  ["worksheets", "學習單"],
  ["resources", "資源"],
];

const paramsFor = (tab: CommunityTab, kind: WallKind): Record<string, string> => ({
  ...(tab === "explore" ? {} : { tab }),
  ...(kind === "resources" && tab !== "mine" ? { kind } : {}),
});

/**
 * 社群 (/community, only while the PI's switch is on): 探索, 我的收藏 and 我的分享 as tabs kept in
 * `?tab=`. With the second switch on, 探索 and 我的收藏 also have a 學習單｜資源 choice (`?kind=`)
 * and 分享資源 is offered. With the switch off the page does not exist for teachers: it sends them home.
 */
export function CommunityPage() {
  useDocumentTitle("社群分享");
  const { config, communityEnabled, communityResourcesEnabled } = useApp();
  const ids = useId();
  const [params, setParams] = useSearchParams();
  const [composing, setComposing] = useState(false);
  // Bumped after a resource is shared, so 我的分享 reads the lists again.
  const [mineRevision, setMineRevision] = useState(0);
  if (config === null) return <Loading />;
  if (!communityEnabled) return <Navigate to="/" replace />;
  const tab = tabFromParam(params.get("tab"));
  const kind: WallKind = communityResourcesEnabled && params.get("kind") === "resources" ? "resources" : "worksheets";
  return (
    <section className="com-page" aria-labelledby={`${ids}-h`}>
      <div className="page-intro">
        <h1 id={`${ids}-h`}>社群分享</h1>
        <p>
          {communityResourcesEnabled
            ? "看看其他老師分享的學習單和資源，收藏起來，或把學習單拿來改成自己的版本。你的學習單預設不公開，要不要分享由你決定。"
            : "看看其他老師分享的學習單，收藏起來，或拿來改成自己的版本。你的學習單預設不公開，要不要分享由你決定。"}
        </p>
        {communityResourcesEnabled && (
          <p>
            <button type="button" className="primary-button" onClick={() => setComposing(true)}>
              分享資源
            </button>
          </p>
        )}
      </div>
      <Tabs
        label="社群分享的內容"
        tabs={COMMUNITY_TABS}
        current={tab}
        panelId={`${ids}-panel`}
        onChange={(next) => setParams(paramsFor(next, kind), { replace: true })}
      />
      <div id={`${ids}-panel`} role="tabpanel" aria-labelledby={`${ids}-panel-tab-${tab}`} className="library-tabpanel">
        <h2 className="sr-only">{COMMUNITY_TABS.find(([key]) => key === tab)?.[1]}</h2>
        {communityResourcesEnabled && tab !== "mine" && (
          <div className="com-kinds" role="group" aria-label="看哪一種分享">
            {WALL_KINDS.map(([key, label]) => (
              <button
                key={key}
                type="button"
                className="chip lib-filter"
                aria-pressed={kind === key}
                onClick={() => setParams(paramsFor(tab, key), { replace: true })}
              >
                {label}
              </button>
            ))}
          </div>
        )}
        {tab !== "mine" && kind === "worksheets" && <BrowseTab key={tab} kind={tab} />}
        {tab !== "mine" && kind === "resources" && <ResourceTab key={tab} kind={tab} />}
        {tab === "mine" && <MineTab key={mineRevision} />}
      </div>
      {composing && (
        <ResourceDialog
          onClose={() => setComposing(false)}
          onSaved={() => {
            setComposing(false);
            setMineRevision((n) => n + 1);
            setParams(paramsFor("mine", "worksheets"), { replace: true });
          }}
        />
      )}
      <BasketBar />
    </section>
  );
}
