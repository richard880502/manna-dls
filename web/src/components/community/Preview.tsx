import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { CommunityMeta, CommunityPreview, WsLevel } from "../../api/types";
import { LEVEL_LABEL } from "../../lib/worksheet";
import { Dialog } from "../Dialog";
import { ErrorText, Loading } from "../common";
import { SheetPreview } from "../prep/SheetPreview";
import { BlockPicker } from "./BlockPicker";
import { Counts } from "./Counts";
import { PostExtras } from "./PostText";
import { ReportButton } from "./ReportDialog";
import { StickerRow } from "./StickerRow";
import { outputLabel } from "./labels";
import { OwnerName } from "./OwnerName";


/**
 * The near full-screen preview of one shared worksheet: what is printed on it (student version,
 * read-only) beside the owner's name as they chose to show it, the counts and the actions.
 * Focus stays inside, Esc and × close it and focus goes back to the tile that opened it.
 */
export function PreviewOverlay({
  card,
  busy,
  onClose,
  onToggleSave,
  onRemix,
  onSticker,
  review,
}: {
  card: CommunityMeta;
  busy: boolean;
  onClose: () => void;
  onToggleSave: (card: CommunityMeta) => void;
  onRemix: (card: CommunityMeta) => void;
  /** Give (a key), change, or take back (`null`) the viewer's sticker; without it the row is not shown. */
  onSticker?: (card: CommunityMeta, sticker: string | null) => void;
  /** The PI looking at a reported post: no save, remix, block picking or report. */
  review?: boolean;
}) {
  const [level, setLevel] = useState<WsLevel | null>(null);
  const [loaded, setLoaded] = useState<{ key: string; preview: CommunityPreview | null; error: string | null } | null>(
    null,
  );
  const key = `${card.id}:${level ?? ""}`;
  useEffect(() => {
    let alive = true;
    api.community
      .preview(card.id, level ?? undefined)
      .then((preview) => alive && setLoaded({ key, preview, error: null }))
      .catch((err: unknown) => alive && setLoaded({ key, preview: null, error: errorMessage(err) }));
    return () => {
      alive = false;
    };
  }, [card.id, level, key]);
  const current = loaded?.key === key ? loaded : null;
  const preview = current?.preview ?? null;
  const load = useCallback((imageId: number) => api.community.picture(card.id, imageId), [card.id]);
  const levels = card.levels;
  const kind = outputLabel(card.output);

  return (
    <Dialog title={card.title || "未命名的學習單"} size="large" className="com-dialog" onClose={onClose}>
      <div className="com-ov">
        <div className="com-ov-sheet">
          {!current && <Loading label="正在打開學習單…" />}
          <ErrorText message={current?.error} />
          {preview && (
            <SheetPreview
              sheet={preview.sheet}
              pictures={{ worksheetId: card.id, load }}
            />
          )}
        </div>
        <aside className="com-ov-side" aria-label="這份學習單">
          <p className="com-by">
            <OwnerName name={card.owner_name} ownerKey={card.owner_key} avatar={card.owner_avatar ?? null} mine={card.is_mine} />
            {kind && <span className="soft-tag">{kind}</span>}
          </p>
          <Counts saves={card.saves} remixes={card.remixes} stickers={card.stickers} />
          {preview && <PostExtras note={preview.note} links={preview.links} images={preview.images} label="作者的說明" />}
          {preview?.resources && preview.resources.length > 0 && (
            <div className="com-ov-resources">
              <p className="field-hint">搭配這份學習單的資源（在社群的「資源」可以找到）：</p>
              <ul>
                {preview.resources.map((r) => (
                  <li key={r.id}>{r.title}</li>
                ))}
              </ul>
            </div>
          )}
          {levels.length > 1 && (
            <div className="com-levels" role="group" aria-label="版本">
              {levels.map((l) => (
                <button
                  key={l}
                  type="button"
                  className="chip is-small lib-filter"
                  aria-pressed={(level ?? preview?.level ?? levels[0]) === l}
                  onClick={() => setLevel(l)}
                >
                  {LEVEL_LABEL[l]}
                </button>
              ))}
            </div>
          )}
          {preview && !review && (card.allow_remix || card.is_mine) && (
            <BlockPicker
              worksheetId={card.id}
              title={card.title}
              ownerName={card.is_mine ? `${card.owner_name}（你）` : card.owner_name}
              ownerKey={card.owner_key ?? null}
              levels={card.levels}
              blocks={preview.blocks}
            />
          )}
          {review ? null : card.is_mine ? (
            <p className="field-hint">這是你分享的學習單，其他老師看到的就是這個樣子。</p>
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
              {card.allow_remix ? (
                <button type="button" className="primary-button" disabled={busy} onClick={() => onRemix(card)}>
                  拿來改
                </button>
              ) : (
                <p className="field-hint">這份學習單的老師沒有開放改編。</p>
              )}
              <ReportButton kind="worksheet" id={card.id} />
            </div>
          )}
          {!review && !card.is_mine && onSticker && (
            <div className="com-ov-sticker">
              <p className="field-hint">
                {card.my_sticker ? "你送了一張貼紙。再按一次可以收回，也可以換一張。" : "覺得好用？送一張貼紙給作者。作者會看到是哪一張，不會知道是誰送的。"}
              </p>
              <StickerRow
                current={card.my_sticker ?? null}
                busy={busy}
                onPick={(key) => onSticker(card, key)}
                onClear={() => onSticker(card, null)}
              />
            </div>
          )}
          {!review && !card.is_mine && card.allow_remix && (
            <p className="field-hint">「拿來改」會在你的作品裡做一份自己的副本，原作者不會知道是誰改的。</p>
          )}
        </aside>
      </div>
    </Dialog>
  );
}
