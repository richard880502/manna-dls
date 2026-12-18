import { useState } from "react";
import { api } from "../../api/client";
import type { ResourceCard } from "../../api/types";
import { useLoad } from "../../lib/useLoad";
import { Dialog } from "../Dialog";
import { ErrorText, Loading } from "../common";
import { Counts } from "./Counts";
import { ReportButton } from "./ReportDialog";
import { SaveButton } from "./SaveButton";
import { LinkText, PostLinks, PostPictures } from "./PostText";
import { ResourceRelations, WorksheetPeek } from "./ResourceRelations";
import { OwnerName } from "./OwnerName";

/**
 * A resource in full: the text, the pictures (click to enlarge), the links and 收藏. The card the
 * teacher clicked gives the header at once; the text comes from the server.
 */
export function ResourceDetailDialog({
  card,
  busy,
  onClose,
  onToggleSave,
  review,
}: {
  card: ResourceCard;
  busy: boolean;
  onClose: () => void;
  onToggleSave: (card: ResourceCard) => void;
  /** The PI looking at a reported post: no save, no report. */
  review?: boolean;
}) {
  const { data: detail, error, loading } = useLoad(() => api.community.resources.get(card.id), card.id);
  // The linked worksheet's preview takes the place of this dialog while it is open.
  const [peek, setPeek] = useState<number | null>(null);
  const links = detail?.links ?? card.links;
  const images = detail?.images ?? card.images;
  if (peek !== null) return <WorksheetPeek id={peek} onClose={() => setPeek(null)} />;

  return (
    <Dialog title={card.title} className="com-dialog com-rdetail" onClose={onClose}>
      <div className="com-ov">
        <div className="com-rd-media">
          {loading && <Loading label="正在打開…" />}
          <ErrorText message={error} />
          {detail && detail.body.trim() !== "" && <LinkText text={detail.body} />}
          <PostLinks links={links} players />
          <PostPictures images={images} label="圖片" />
        </div>
        <aside className="com-ov-side" aria-label="這則資源">
          <p className="com-by">
            <OwnerName name={card.owner_name} ownerKey={card.owner_key} avatar={card.owner_avatar ?? null} mine={card.is_mine} />
          </p>
          <Counts saves={card.saves} />
          {!review && <ResourceRelations card={card} detail={detail} onPeek={setPeek} />}
          {review ? null : card.is_mine ? (
            <p className="field-hint">這是你分享的資源，其他老師看到的就是這個樣子。</p>
          ) : (
            <div className="button-row">
              <SaveButton card={card} busy={busy} onToggle={() => onToggleSave(card)} />
              <ReportButton kind="resource" id={card.id} />
            </div>
          )}
        </aside>
      </div>
    </Dialog>
  );
}
