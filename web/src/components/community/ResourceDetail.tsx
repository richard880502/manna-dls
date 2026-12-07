import { useEffect, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { ResourceCard, ResourceDetail as Detail } from "../../api/types";
import { Dialog } from "../Dialog";
import { ErrorText, Loading } from "../common";
import { Counts } from "./Counts";
import { ReportButton } from "./ReportDialog";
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
  const [loaded, setLoaded] = useState<{ id: number; detail: Detail | null; error: string | null } | null>(null);
  useEffect(() => {
    let alive = true;
    api.community.resources
      .get(card.id)
      .then((detail) => alive && setLoaded({ id: card.id, detail, error: null }))
      .catch((err: unknown) => alive && setLoaded({ id: card.id, detail: null, error: errorMessage(err) }));
    return () => {
      alive = false;
    };
  }, [card.id]);
  // The linked worksheet's preview takes the place of this dialog while it is open.
  const [peek, setPeek] = useState<number | null>(null);
  const current = loaded?.id === card.id ? loaded : null;
  const detail = current?.detail ?? null;
  const links = detail?.links ?? card.links;
  const images = detail?.images ?? card.images;
  if (peek !== null) return <WorksheetPeek id={peek} onClose={() => setPeek(null)} />;

  return (
    <Dialog title={card.title} className="com-dialog com-rdetail" onClose={onClose}>
      <div className="com-rd">
        <p className="com-by">
          <OwnerName name={card.owner_name} ownerKey={card.owner_key} avatar={card.owner_avatar ?? null} mine={card.is_mine} />
        </p>
        <Counts saves={card.saves} />
        {!current && <Loading label="正在打開…" />}
        <ErrorText message={current?.error} />
        {detail && detail.body.trim() !== "" && <LinkText text={detail.body} />}
        <PostPictures images={images} label="圖片" />
        <PostLinks links={links} />
        {!review && <ResourceRelations card={card} detail={detail} onPeek={setPeek} />}
        {review ? null : card.is_mine ? (
          <p className="field-hint">這是你分享的資源，其他老師看到的就是這個樣子。</p>
        ) : (
          <div className="button-row">
            <button
              type="button"
              className="secondary-button"
              aria-pressed={card.saved}
              aria-disabled={busy || undefined}
              onClick={() => {
                if (!busy) onToggleSave(card);
              }}
            >
              收藏
            </button>
            <ReportButton kind="resource" id={card.id} />
          </div>
        )}
      </div>
    </Dialog>
  );
}
