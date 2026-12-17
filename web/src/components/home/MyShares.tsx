import { useId } from "react";
import { Link } from "react-router";
import { api } from "../../api/client";
import { useLoad } from "../../lib/useLoad";
import { ItemSticker, StickerTotal } from "./StickerSlot";
import { BorrowCount, Thumb } from "./Thumb";
import { Loading } from "../common";

const SHOWN = 5;

/** 「我的分享」: how often her shared worksheets were borrowed, and the ones on the wall, most borrowed first. */
export function MyShares() {
  const id = useId();
  const { data, error, reload } = useLoad(async () => {
    const [page, summary] = await Promise.all([
      api.community.mine({ shared_only: true, sort: "remixed", limit: SHOWN }),
      api.community.mineSummary(),
    ]);
    return { items: page.items.filter((item) => !item.hidden), summary };
  });
  return (
    <section className="home-card my-shares" aria-labelledby={`${id}-title`}>
      <h2 id={`${id}-title`}>我的分享</h2>
      {error ? (
        <p className="quiet-note">
          沒有讀到。
          <button type="button" className="text-link" onClick={reload}>
            再試一次
          </button>
        </p>
      ) : !data ? (
        <Loading label="載入中…" />
      ) : data.items.length === 0 ? (
        <p className="empty-line">
          還沒有分享出去的學習單。到 <Link to="/prep">備課</Link> 選一份分享看看。
        </p>
      ) : (
        <>
          <p className="share-summary">
            被借用 <strong>{data.summary.remixes}</strong> 次
            <StickerTotal summary={data.summary} />
          </p>
          <ul className="share-list">
            {data.items.map((item) => (
              <li key={item.id} className="share-row">
                <Link className="share-link" to={`/worksheets/${item.id}`}>
                  <Thumb sheet={item.cover} id={item.id} />
                  <span className="share-text">
                    <span className="share-title">{item.title}</span>
                    <ItemSticker item={item} />
                  </span>
                  <BorrowCount count={item.remixes} />
                </Link>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
