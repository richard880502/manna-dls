import { Link } from "react-router";

/** The page of a card (#313): what a teacher shares under one name. */
export const cardPath = (key: string) => `/community/teachers/${encodeURIComponent(key)}`;

/**
 * The name a post is shown under. A research id or 「王老師」 links to that name's card; 「一位老師」
 * has none (`ownerKey` is null), so it stays plain text and leads nowhere.
 */
export function OwnerName({
  name,
  ownerKey,
  mine = false,
  className = "com-owner",
}: {
  name: string;
  ownerKey?: string | null;
  /** The viewer's own post: 「（你）」 after the name. */
  mine?: boolean;
  className?: string;
}) {
  const text = mine ? `${name}（你）` : name;
  if (!ownerKey) return <span className={className}>{text}</span>;
  return (
    <Link className={`${className} owner-link`} to={cardPath(ownerKey)} title={`看${name}分享的其他作品`}>
      {text}
    </Link>
  );
}
