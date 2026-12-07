import { Link } from "react-router";
import type { Avatar as AvatarData } from "../../api/types";
import { Avatar } from "../avatar/Avatar";

/** The page of a card (#313): what a teacher shares under one name. */
export const cardPath = (key: string) => `/community/teachers/${encodeURIComponent(key)}`;

/**
 * The name a post is shown under. A 公開名稱 links to her card, with her 大頭貼 before it when
 * `avatar` is given (community tiles); 「一位老師」 has no card (`ownerKey` is null), so it stays
 * plain text and leads nowhere.
 */
export function OwnerName({
  name,
  ownerKey,
  avatar,
  mine = false,
  className = "com-owner",
}: {
  name: string;
  ownerKey?: string | null;
  /** Her 大頭貼; `undefined` draws none (lines of text such as 改編自), `null` draws the letter. */
  avatar?: AvatarData | null;
  /** The viewer's own post: 「（你）」 after the name. */
  mine?: boolean;
  className?: string;
}) {
  const text = mine ? `${name}（你）` : name;
  const face =
    avatar !== undefined && ownerKey ? (
      <Avatar name={name} avatar={avatar} source={{ kind: "card", key: ownerKey }} size="sm" className="owner-avatar" />
    ) : null;
  if (!ownerKey) return <span className={className}>{text}</span>;
  return (
    <Link className={`${className} owner-link`} to={cardPath(ownerKey)} title={`看${name}的名片`}>
      {face}
      {text}
    </Link>
  );
}
