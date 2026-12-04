import { useEffect, useState } from "react";
import { Link } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { CommunityMeta, ResourceCard, ResourceDetail as Detail } from "../../api/types";
import { useLoad } from "../../lib/useLoad";
import { Dialog } from "../Dialog";
import { ErrorText, Loading } from "../common";
import { PreviewOverlay } from "./Preview";
import { RemixOfferDialog } from "./RemixOfferDialog";
import { useCardActions } from "./useCardActions";

const unitNote = (unit?: string) => (unit ? `（${unit}）` : "");

/**
 * What a resource is linked to, and 用在我的學習單. The others read the lesson's name and may open
 * the linked worksheet's preview (`onPeek`: the detail dialog gives way to the preview, as the
 * app has one dialog at a time); the owner reads where the link points and whether the others see it.
 */
export function ResourceRelations({
  card,
  detail,
  onPeek,
}: {
  card: ResourceCard;
  detail: Detail | null;
  onPeek: (worksheetId: number) => void;
}) {
  const [using, setUsing] = useState(false);
  const own = detail?.link;
  return (
    <>
      {own && (
        <p className="field-hint com-rd-link">
          你把這則資源連到{own.kind === "lesson" ? "課例" : "學習單"}「{own.title}」{unitNote(own.unit_title)}。
          {own.shown_to_others
            ? own.kind === "lesson"
              ? "其他老師看得到這一課的名稱。"
              : "其他老師看得到這份學習單。"
            : own.kind === "lesson"
              ? "資源分享之後，其他老師會看到這一課的名稱。"
              : "其他老師現在看不到：需要這則資源和那份學習單都已分享，而且顯示名稱相同。"}
        </p>
      )}
      {!own && card.related_lesson && (
        <p className="com-rd-link">
          用在這一課：「{card.related_lesson.title}」{unitNote(card.related_lesson.unit_title)}
        </p>
      )}
      {!own && card.related_worksheet && (
        <p className="com-rd-link">
          搭配學習單：「{card.related_worksheet.title.trim() || "未命名的學習單"}」{" "}
          <button type="button" className="text-link is-plain" onClick={() => onPeek(card.related_worksheet!.id)}>
            看學習單
          </button>
        </p>
      )}
      {using ? (
        <UseForm card={card} onClose={() => setUsing(false)} />
      ) : (
        <div className="button-row">
          <button type="button" className="secondary-button" onClick={() => setUsing(true)}>
            用在我的學習單
          </button>
        </div>
      )}
    </>
  );
}

/** The linked worksheet's preview, in place of the resource's dialog; closing goes back to it. */
export function WorksheetPeek({ id, onClose }: { id: number; onClose: () => void }) {
  const [meta, setMeta] = useState<CommunityMeta | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    api.community
      .preview(id)
      .then((preview) => alive && setMeta(preview))
      .catch((err: unknown) => alive && setError(errorMessage(err)));
    return () => {
      alive = false;
    };
  }, [id]);
  const actions = useCardActions((_, change) => setMeta((c) => (c && change ? { ...c, ...change } : null)));
  if (!meta) {
    return (
      <Dialog title="搭配的學習單" onClose={onClose}>
        {error ? <ErrorText message={error} /> : <Loading label="正在打開學習單…" />}
      </Dialog>
    );
  }
  return (
    <>
      <PreviewOverlay
        card={meta}
        busy={actions.busyId === meta.id}
        onClose={onClose}
        onToggleSave={(c) => void actions.toggleSave(c)}
        onRemix={(c) => void actions.remix(c)}
        onSticker={(c, s) => void actions.sticker(c, s)}
      />
      <RemixOfferDialog actions={actions} />
    </>
  );
}

/** Pick one of the teacher's own worksheets to hang the resource on (the block is picked there). */
function UseForm({ card, onClose }: { card: ResourceCard; onClose: () => void }) {
  const sheets = useLoad(() => api.listWorksheets(), undefined);
  const [picked, setPicked] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<{ id: number; title: string } | null>(null);
  const list = sheets.data ?? [];
  const chosen = picked ?? list[0]?.id ?? null;

  async function add() {
    if (chosen === null) return;
    setBusy(true);
    setError(null);
    try {
      await api.worksheetResources.add(chosen, { post_id: card.id });
      setDone({ id: chosen, title: list.find((w) => w.id === chosen)?.title ?? "" });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="com-use" role="group" aria-label="用在我的學習單">
      <p className="field-hint">
        把這則資源放在你的學習單旁邊當參考。只有你看得到：不會印在學習單上、不會匯出，也不會跟著分享出去；
        資源被撤回或隱藏之後，這裡也就看不到了。
      </p>
      {sheets.error === null && sheets.data !== null && list.length === 0 && (
        <p className="field-hint">你還沒有學習單。先做一份學習單，再回來加。</p>
      )}
      {list.length > 0 && !done && (
        <div>
          <label className="field-label" htmlFor="use-resource-sheet">
            要放在哪一份學習單？
          </label>
          <select id="use-resource-sheet" value={chosen ?? ""} onChange={(e) => setPicked(Number(e.target.value))}>
            {list.map((w) => (
              <option key={w.id} value={w.id}>
                {w.title.trim() || "未命名的學習單"}
              </option>
            ))}
          </select>
        </div>
      )}
      {done && (
        <p role="status">
          已經放在「{done.title.trim() || "未命名的學習單"}」。<Link to={`/worksheets/${done.id}`}>打開這份學習單</Link>
          ，在左邊的「搭配資源」可以選放在哪一區。
        </p>
      )}
      <ErrorText message={error ?? sheets.error} />
      <div className="button-row">
        {!done && (
          <button type="button" className="primary-button" disabled={busy || chosen === null} onClick={() => void add()}>
            放上去
          </button>
        )}
        <button type="button" className="text-link is-plain" disabled={busy} onClick={onClose}>
          {done ? "關閉" : "取消"}
        </button>
      </div>
    </div>
  );
}
