import type { WsSheet } from "../../api/types";
import { Cover } from "../community/Cover";
import { Icon } from "../Icon";

/** A worksheet's cover, small: the thumbnail in 本週熱門 and 我的分享. */
export function Thumb({ sheet, id }: { sheet: WsSheet | null; id: number }) {
  return (
    <span className="home-thumb">
      <Cover sheet={sheet} tint={id} />
    </span>
  );
}

/** The borrow icon and how many times a worksheet was taken. */
export function BorrowCount({ count }: { count: number }) {
  return (
    <span className="borrow-count" role="img" aria-label={`被借用 ${count} 次`}>
      <Icon name="copy" />
      <span aria-hidden="true">{count}</span>
    </span>
  );
}
