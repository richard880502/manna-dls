import { date } from "../../lib/time";
import { useCallback, useEffect, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { CommunityMine, CommunityShareState } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { scrollToEl } from "../../lib/scroll";
import { ErrorText, Loading } from "../common";
import { Counts } from "./Counts";
import { Cover } from "./Cover";
import { outputLabel, ownNameShown } from "./labels";
import { MyResources } from "./MyResources";
import { OwnPicker } from "./OwnPicker";
import { ShareDialog } from "./ShareDialog";
import { StickerFace } from "./StickerRow";
import { stickerOf } from "../../lib/stickers";

/** A page added to the list; rows already there are skipped (two loads can ask for the same page). */
function appendPage(list: CommunityMine[] | null, page: CommunityMine[]): CommunityMine[] {
  const have = new Set((list ?? []).map((i) => i.id));
  return [...(list ?? []), ...page.filter((i) => !have.has(i.id))];
}

/** 我的分享: every worksheet of the teacher's with a plain 不公開／已分享 switch. */
export function MineTab() {
  const { teacher, communityResourcesEnabled } = useApp();
  const [items, setItems] = useState<CommunityMine[] | null>(null);
  const [total, setTotal] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<CommunityMine | null>(null);
  const [picking, setPicking] = useState<CommunityMine | null>(null);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  // A notification leads here with ?worksheet=<id>: that row is loaded, scrolled to and focused once.
  const [params] = useSearchParams();
  const raw = params.get("worksheet");
  const parsed = raw === null ? NaN : Number(raw);
  const targetId = Number.isInteger(parsed) && parsed > 0 ? parsed : null;
  /** The target already brought into view: a second notification names another one and aims again. */
  const aimed = useRef<number | null>(null);

  useEffect(() => {
    let alive = true;
    api.community
      .mine()
      .then((page) => {
        if (!alive) return;
        setItems(page.items);
        setTotal(page.total);
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setItems([]);
        setError(errorMessage(err));
      });
    return () => {
      alive = false;
    };
  }, []);

  const loadMore = useCallback(async () => {
    if (items === null) return;
    setLoadingMore(true);
    try {
      const page = await api.community.mine({ offset: items.length });
      setItems((list) => appendPage(list, page.items));
      setTotal(page.total);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoadingMore(false);
    }
  }, [items]);

  // The row a notification points at may be on a later page: load more until it shows or all are in.
  // Its own loop, so the 顯示更多 button's loadingMore is never touched from here.
  const gaveUp = useRef<number | null>(null);
  useEffect(() => {
    if (targetId === null || items === null || gaveUp.current === targetId) return undefined;
    if (items.some((i) => i.id === targetId) || items.length >= total) return undefined;
    let alive = true;
    api.community
      .mine({ offset: items.length })
      .then((page) => {
        if (!alive) return;
        // Nothing new (an empty page, or one 顯示更多 fetched at the same time): asking again would loop.
        const have = new Set(items.map((i) => i.id));
        if (!page.items.some((i) => !have.has(i.id))) {
          gaveUp.current = targetId;
          return;
        }
        setItems((list) => appendPage(list, page.items));
        setTotal(page.total);
      })
      .catch(() => {
        // The row stays unfound; 顯示更多 is still there for her, and we stop asking.
        if (alive) gaveUp.current = targetId;
      });
    return () => {
      alive = false;
    };
  }, [targetId, items, total]);

  // Once per target: bring the row into view and put the focus on its title.
  useEffect(() => {
    if (targetId === null || items === null || aimed.current === targetId) return;
    const item = items.find((i) => i.id === targetId);
    if (!item) return;
    const el = document.getElementById(`mine-ws-${item.id}`);
    if (!el) return;
    aimed.current = targetId;
    el.querySelector<HTMLAnchorElement>("a")?.focus({ preventScroll: true });
    scrollToEl(el, "center");
  }, [targetId, items]);

  const applied = (state: CommunityShareState) =>
    setItems((list) =>
      (list ?? []).map((i) =>
        i.id === state.id
          ? {
              ...i,
              shared: state.shared,
              shared_at: state.shared_at,
              name: state.name,
              allow_remix: state.allow_remix,
              hidden: state.hidden,
              note: state.note,
              links: state.links,
              images: state.images,
            }
          : i,
      ),
    );

  async function unshare(item: CommunityMine) {
    setBusyId(item.id);
    setError(null);
    try {
      applied(await api.community.share(item.id, { shared: false }));
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div className="com-mine">
      <p className="lead">
        分享是你自己決定的，預設都不公開。打開開關前會先告訴你別人看得到什麼，也隨時可以撤回。
      </p>
      <ErrorText message={error} />
      {items === null && <Loading />}
      {items !== null && items.length === 0 && !error && (
        <div className="com-empty">
          <p>
            還沒有可以分享的學習單。先<Link to="/">做一份學習單</Link>，產生好之後再回來分享。
          </p>
        </div>
      )}
      {items !== null && items.length > 0 && !items.some((item) => item.shared) && (
        <p className="field-hint">
          你還沒有分享學習單。在下面打開「不公開」的開關，或到<Link to="/prep">我的備課</Link>按學習單的「分享」，都可以分享。
        </p>
      )}
      {items !== null && items.length > 0 && (
        <ul className="com-rows" aria-label="我的學習單">
          {items.map((item) => {
            const kind = outputLabel(item.output);
            const stickerKinds = (item.sticker_kinds ?? []).filter((k) => stickerOf(k.sticker) !== null);
            return (
              <li key={item.id} id={`mine-ws-${item.id}`} className={targetId === item.id ? "com-row is-target" : "com-row"}>
                <div className="com-row-cover">
                  <Cover sheet={item.cover} tint={item.id} title={item.title} />
                </div>
                <div className="com-row-main">
                  <h3 className="com-row-title">
                    <Link to={`/worksheets/${item.id}`}>{item.title || "未命名的學習單"}</Link>
                  </h3>
                  <p className="com-row-meta">
                    {kind && <span className="soft-tag">{kind}</span>} 修改於 {date(item.updated_at)}
                  </p>
                  {item.hidden && <p className="com-row-meta com-hidden">主持人已將這則分享隱藏</p>}
                  {item.shared && (
                    <>
                      <p className="com-row-meta">
                        名稱顯示為「{ownNameShown(item.name, teacher?.public_name)}」，
                        {item.allow_remix ? "允許改編" : "不開放改編"}
                      </p>
                      <Counts saves={item.saves} remixes={item.remixes} stickers={item.stickers} />
                      {stickerKinds.length > 0 && (
                        <ul className="com-row-stickers" aria-label="收到的貼紙">
                          {stickerKinds.map((k) => (
                            <li key={k.sticker}>
                              <StickerFace sticker={k.sticker} small /> <span>×{k.count}</span>
                            </li>
                          ))}
                        </ul>
                      )}
                    </>
                  )}
                </div>
                <div className="com-row-switch">
                  <button
                    type="button"
                    role="switch"
                    className="com-switch"
                    aria-checked={item.shared}
                    aria-label={`分享：${item.title || "未命名的學習單"}`}
                    disabled={busyId === item.id}
                    onClick={() => (item.shared ? void unshare(item) : setDialog(item))}
                  >
                    <span className="com-switch-track" aria-hidden="true" />
                    <span className="com-switch-text">{item.shared ? "已分享" : "不公開"}</span>
                  </button>
                  {item.shared && (
                    <button type="button" className="text-link is-plain" onClick={() => setDialog(item)}>
                      分享設定
                    </button>
                  )}
                  {item.cover && (
                    <button
                      type="button"
                      className="text-link is-plain"
                      aria-label={`挑大題：${item.title || "未命名的學習單"}`}
                      onClick={() => setPicking(item)}
                    >
                      挑大題
                    </button>
                  )}
                </div>
              </li>
            );
          })}
        </ul>
      )}
      {items !== null && items.length < total && (
        <p className="lib-more">
          <button type="button" className="secondary-button" disabled={loadingMore} onClick={() => void loadMore()}>
            {loadingMore ? "載入中…" : "顯示更多"}
          </button>
        </p>
      )}
      {communityResourcesEnabled && <MyResources />}
      {picking && <OwnPicker item={picking} onClose={() => setPicking(null)} />}
      {dialog && (
        <ShareDialog
          item={dialog}
          onClose={() => setDialog(null)}
          onShared={(state) => {
            applied(state);
            setDialog(null);
          }}
          onUnshared={(state) => {
            applied(state);
            setDialog(null);
          }}
        />
      )}
    </div>
  );
}
