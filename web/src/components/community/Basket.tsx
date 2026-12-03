import { Fragment, useCallback, useEffect, useId, useState } from "react";
import { useNavigate } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { CommunityComposeRequest } from "../../api/types";
import { Dialog, useDialogGuard } from "../Dialog";
import { ErrorText } from "../common";
import { useBasket, type BasketBlock } from "./useBasket";

export const DEFAULT_COMPOSE_TITLE = "組合學習單";

/** Consecutive blocks of one worksheet are one part: the order of the blocks is the caller's. */
export function partsOf(blocks: BasketBlock[]): CommunityComposeRequest["parts"] {
  const parts: CommunityComposeRequest["parts"] = [];
  for (const b of blocks) {
    const last = parts[parts.length - 1];
    if (last && last.worksheet_id === b.worksheet_id) last.block_ids.push(b.block_id);
    else parts.push({ worksheet_id: b.worksheet_id, block_ids: [b.block_id] });
  }
  return parts;
}

/** Makes the worksheet; on success the basket is emptied and the teacher goes to it. */
function useCompose() {
  const basket = useBasket();
  const navigate = useNavigate();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** Worksheets of the basket that can no longer be taken from. */
  const [gone, setGone] = useState<number[]>([]);
  const { worksheetIds } = basket;

  const check = useCallback(async () => {
    if (worksheetIds.length === 0) return setGone([]);
    try {
      setGone((await api.community.composeAvailability(worksheetIds)).unavailable);
    } catch {
      // The answer only marks sources; composing says what is wrong.
    }
  }, [worksheetIds]);

  const run = useCallback(
    async (title: string) => {
      setBusy(true);
      setError(null);
      try {
        const body: CommunityComposeRequest = { parts: partsOf(basket.blocks) };
        if (title.trim()) body.title = title.trim();
        const { worksheet_id } = await api.community.compose(body);
        basket.clear();
        void navigate(`/worksheets/${worksheet_id}`);
        return true;
      } catch (err) {
        setError(errorMessage(err));
        void check();
        return false;
      } finally {
        setBusy(false);
      }
    },
    [basket, navigate, check],
  );
  return { busy, error, gone, run, check, clearError: () => setError(null) };
}

/** 組合籃: shown at the bottom of the community page whenever it holds something. */
export function BasketBar() {
  const basket = useBasket();
  const compose = useCompose();
  const [open, setOpen] = useState(false);
  if (basket.blocks.length === 0) return null;
  const sources = basket.worksheetIds.length;

  return (
    <>
      <div className="com-basket" role="region" aria-label="組合籃">
        <p className="com-basket-text">
          已挑 {basket.blocks.length} 個大題，來自 {sources} 份學習單
        </p>
        <div className="button-row">
          <button type="button" className="secondary-button" onClick={() => setOpen(true)}>
            查看
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={compose.busy}
            onClick={() =>
              void compose.run("").then((ok) => {
                if (!ok) setOpen(true);
              })
            }
          >
            {compose.busy ? "合成中…" : "合成一份學習單"}
          </button>
          <button type="button" className="text-link is-plain" disabled={compose.busy} onClick={basket.clear}>
            清空
          </button>
        </div>
      </div>
      {open && <BasketDialog compose={compose} onClose={() => setOpen(false)} />}
    </>
  );
}

function BasketDialog({ compose, onClose }: { compose: ReturnType<typeof useCompose>; onClose: () => void }) {
  const ids = useId();
  const basket = useBasket();
  const [title, setTitle] = useState("");
  const { check } = compose;
  useEffect(() => {
    void check();
  }, [check]);
  // Closing is never blocked by what is typed: the title is one line.
  useDialogGuard({ busy: compose.busy });

  return (
    <Dialog title="組合籃" size="large" onClose={onClose} busy={compose.busy}>
      <div className="com-basket-dialog">
        <p className="field-hint">合成的學習單是你自己的副本，原作者不會知道是誰改的。</p>
        {basket.mixedLevels && (
          <p className="field-hint" role="note">
            這幾份學習單的版本不一樣，合成後會以第一份的版本為準：其他學習單的大題在每個版本印一樣的內容，或只留一般版的內容。
          </p>
        )}
        <ErrorText message={compose.error} />
        {basket.blocks.length === 0 ? (
          <p className="field-hint">組合籃是空的。</p>
        ) : (
          <ol className="com-basket-list">
            {basket.blocks.map((b, index) => {
              const previous = basket.blocks[index - 1];
              const heading = !previous || previous.worksheet_id !== b.worksheet_id;
              const unavailable = compose.gone.includes(b.worksheet_id);
              const name = `${b.label ? `${b.label} ` : ""}${b.title.trim() || "（沒有標題）"}`;
              return (
                <Fragment key={`${b.worksheet_id}:${b.block_id}`}>
                  {heading && (
                    <li className="com-basket-source">
                      <strong>{b.worksheet_title.trim() || "未命名的學習單"}</strong>
                      <span className="soft-tag">{b.owner_name}</span>
                      {unavailable && (
                        <>
                          <span className="error-text">這份學習單已經取消分享、被主持人隱藏，或不開放改編了。</span>
                          <button
                            type="button"
                            className="small-button"
                            onClick={() => basket.remove(b.worksheet_id)}
                          >
                            從組合籃拿掉這份學習單
                          </button>
                        </>
                      )}
                    </li>
                  )}
                  <li className="com-basket-block">
                    <span className="com-basket-name">{name}</span>
                    <span className="com-basket-acts">
                      <button
                        type="button"
                        className="small-button"
                        aria-label={`上移：${name}`}
                        disabled={index === 0}
                        onClick={() => basket.move(index, -1)}
                      >
                        上移
                      </button>
                      <button
                        type="button"
                        className="small-button"
                        aria-label={`下移：${name}`}
                        disabled={index === basket.blocks.length - 1}
                        onClick={() => basket.move(index, 1)}
                      >
                        下移
                      </button>
                      <button
                        type="button"
                        className="small-button"
                        aria-label={`移除：${name}`}
                        onClick={() => basket.remove(b.worksheet_id, [b.block_id])}
                      >
                        移除
                      </button>
                    </span>
                  </li>
                </Fragment>
              );
            })}
          </ol>
        )}
        <label className="field-label" htmlFor={`${ids}-title`}>
          標題
        </label>
        <input
          id={`${ids}-title`}
          value={title}
          maxLength={80}
          placeholder={DEFAULT_COMPOSE_TITLE}
          disabled={compose.busy}
          onChange={(e) => setTitle(e.target.value)}
        />
        <div className="button-row">
          <button
            type="button"
            className="primary-button"
            disabled={compose.busy || basket.blocks.length === 0}
            onClick={() => void compose.run(title)}
          >
            {compose.busy ? "合成中…" : "合成"}
          </button>
          <button type="button" className="text-link is-plain" disabled={compose.busy} onClick={onClose}>
            關閉
          </button>
        </div>
      </div>
    </Dialog>
  );
}
