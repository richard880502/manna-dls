import { useId, useState } from "react";
import { Link, Navigate, useParams } from "react-router";
import { api } from "../api/client";
import { BasketBar } from "../components/community/Basket";
import { BrowseTab } from "../components/community/BrowseTab";
import { ReportButton } from "../components/community/ReportDialog";
import { ResourceTab } from "../components/community/ResourceTab";
import { TeacherCardHeader } from "../components/community/TeacherCardView";
import { LoadError, Loading } from "../components/common";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useLoad } from "../lib/useLoad";

/** What the card lists while the second switch is on: 學習單 (the default) or 資源. */
type CardKind = "worksheets" | "resources";

/**
 * 一張名片 (/community/teachers/{key})：上面是老師自己選的名字和她公開的資料，下面是她用這個名字
 * 分享的作品。一個名字一張名片，所以代號的名片和姓氏的名片不會互相連。
 */
export function TeacherCardPage() {
  const { key = "" } = useParams<{ key: string }>();
  const { config, communityEnabled, communityResourcesEnabled } = useApp();
  const ids = useId();
  // Kept in local state, not in the address: the card page has nothing else to remember.
  const [kind, setKind] = useState<CardKind>("worksheets");
  const { data, error, reload } = useLoad(() => api.community.teacher(key), key);
  useDocumentTitle(data?.name ?? "名片");
  // Every hook above runs on each render, so the two early returns come after them.
  if (config === null) return <Loading />;
  if (!communityEnabled) return <Navigate to="/" replace />;

  const back = (
    <p className="tcard-back">
      <Link to="/community">← 回到社群分享</Link>
    </p>
  );
  if (data === null) {
    // A key that is wrong or a card that is gone answers 404; the back link is the way out.
    return error === null ? (
      <Loading />
    ) : (
      <>
        {back}
        <LoadError message={error} retry={reload} />
      </>
    );
  }

  return (
    <section className="tcard-page" aria-labelledby={`${ids}-h`}>
      {back}
      {/* The name heading lives inside TeacherCardHeader, so the section is labelled by this line. */}
      <p className="sr-only" id={`${ids}-h`}>
        {data.name} 的名片
      </p>
      <TeacherCardHeader
        name={data.name}
        avatar={data.avatar}
        avatarSource={{ kind: "card", key: data.key }}
        profile={data.profile}
        isMine={data.is_mine}
      />
      {data.is_mine && (
        <p className="tcard-mine">
          這是你的名片，其他老師看到的就是這樣。
          <Link to="/settings#about">在個人設定修改</Link>
        </p>
      )}
      {!data.is_mine && (data.profile !== null || (data.avatar !== null && "image" in data.avatar)) && (
        <div className="tcard-report">
          <ReportButton kind="teacher" id={data.key} />
        </div>
      )}
      <p className="field-hint">這裡只列出用「{data.name}」分享的作品，匿名分享的不會列在這裡。</p>
      <h2>分享的作品</h2>
      {communityResourcesEnabled && (
        <div className="com-kinds" role="group" aria-label="看哪一種分享">
          <button
            type="button"
            className="chip lib-filter"
            aria-pressed={kind === "worksheets"}
            onClick={() => setKind("worksheets")}
          >
            學習單（{data.worksheets}）
          </button>
          <button
            type="button"
            className="chip lib-filter"
            aria-pressed={kind === "resources"}
            onClick={() => setKind("resources")}
          >
            資源（{data.resources}）
          </button>
        </div>
      )}
      {communityResourcesEnabled && kind === "resources" ? (
        <ResourceTab kind="teacher" teacher={data.key} />
      ) : (
        <BrowseTab kind="teacher" teacher={data.key} />
      )}
      <BasketBar />
    </section>
  );
}
