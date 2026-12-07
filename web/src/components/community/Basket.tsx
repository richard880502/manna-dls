import { Fragment, useCallback, useEffect, useId, useState } from "react";
import { useNavigate } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { CommunityComposeRequest } from "../../api/types";
import { Dialog, useDialogGuard } from "../Dialog";
import { ErrorText, Loading } from "../common";
import { MaterialPicker, titleOf, useMaterialLibrary } from "../material/MaterialLibrary";
import { useBasket, type BasketBlock } from "./useBasket";
import { OwnerName } from "./OwnerName";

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

/** What happens to the picked blocks' content: as they are, or adapted to a new text. */
export type ComposeHow =
  | { mode: "as_is" }
  | { mode: "adapt"; materialId: number }
  | { mode: "adapt"; title: string; text: string };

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
    async (title: string, how: ComposeHow = { mode: "as_is" }) => {
      setBusy(true);
      setError(null);
      try {
        const body: CommunityComposeRequest = { parts: partsOf(basket.blocks) };
        if (title.trim()) body.title = title.trim();
        if (how.mode === "adapt") {
          body.mode = "adapt";
          if ("materialId" in how) body.material_id = how.materialId;
          else body.material = how.title.trim() ? { title: how.title.trim(), text: how.text } : { text: how.text };
        }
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
  const [adapt, setAdapt] = useState(false);
  const [way, setWay] = useState<"library" | "paste">("library");
  const [chosen, setChosen] = useState<{ id: number; title: string } | null>(null);
  const [pastedTitle, setPastedTitle] = useState("");
  const [pasted, setPasted] = useState("");
  const { check } = compose;
  const how: ComposeHow | null = !adapt
    ? { mode: "as_is" }
    : way === "library"
      ? chosen
        ? { mode: "adapt", materialId: chosen.id }
        : null
      : pasted.trim()
        ? { mode: "adapt", title: pastedTitle, text: pasted }
        : null;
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
                      <OwnerName className="soft-tag" name={b.owner_name} ownerKey={b.owner_key} />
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
        <fieldset className="com-adapt" disabled={compose.busy}>
          <legend>內容要怎麼處理？</legend>
          <label className="check-row">
            <input type="radio" name={`${ids}-how`} checked={!adapt} onChange={() => setAdapt(false)} />
            照原樣搬過來
          </label>
          <label className="check-row">
            <input type="radio" name={`${ids}-how`} checked={adapt} onChange={() => setAdapt(true)} />
            請 Manna 配合新課文調整
          </label>
          {adapt && (
            <>
              <p className="field-hint">
                合成之後，Manna 會一區一區把這幾個大題改成配合你選的課文，並自己套用，你不用一個一個按採用。沒有調整成功的區塊會維持原本的內容；合成當下的版本會留在版本紀錄，想先看看調整前的樣子可以到那裡找。
              </p>
              <div className="com-levels" role="group" aria-label="課文從哪裡來">
                <button type="button" className="chip is-small lib-filter" aria-pressed={way === "library"} onClick={() => setWay("library")}>
                  從教材庫選
                </button>
                <button type="button" className="chip is-small lib-filter" aria-pressed={way === "paste"} onClick={() => setWay("paste")}>
                  貼上課文
                </button>
              </div>
              {way === "library" ? (
                <AdaptLibrary chosen={chosen} onPick={setChosen} />
              ) : (
                <>
                  <label className="field-label" htmlFor={`${ids}-ptitle`}>
                    課文標題（可以不填）
                  </label>
                  <input id={`${ids}-ptitle`} value={pastedTitle} onChange={(e) => setPastedTitle(e.target.value)} />
                  <label className="field-label" htmlFor={`${ids}-ptext`}>
                    課文
                  </label>
                  <textarea id={`${ids}-ptext`} rows={6} value={pasted} onChange={(e) => setPasted(e.target.value)} />
                  <p className="field-hint">貼上的課文會放進你的教材庫。</p>
                </>
              )}
            </>
          )}
        </fieldset>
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
            disabled={compose.busy || basket.blocks.length === 0 || how === null}
            onClick={() => how && void compose.run(title, how)}
          >
            {compose.busy ? "合成中…" : adapt ? "合成並調整" : "合成"}
          </button>
          <button type="button" className="text-link is-plain" disabled={compose.busy} onClick={onClose}>
            關閉
          </button>
        </div>
      </div>
    </Dialog>
  );
}

/** 從教材庫選: the teacher's library, one 選用 each; the chosen one is named. */
function AdaptLibrary({
  chosen,
  onPick,
}: {
  chosen: { id: number; title: string } | null;
  onPick: (material: { id: number; title: string }) => void;
}) {
  const { library, error, reload } = useMaterialLibrary();
  if (error) {
    return (
      <div>
        <ErrorText message={error} />
        <button type="button" className="text-link is-plain" onClick={reload}>
          再試一次
        </button>
      </div>
    );
  }
  if (!library) return <Loading />;
  return (
    <>
      {chosen ? <p className="field-hint">已選：「{chosen.title}」</p> : <p className="field-hint">請先選一篇課文。</p>}
      <MaterialPicker
        library={library}
        currentId={chosen?.id ?? null}
        busy={false}
        onPick={(m) => onPick({ id: m.id, title: titleOf(m) })}
      />
    </>
  );
}
