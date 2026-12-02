import { Fragment } from "react";
import { highlightRanges } from "../../lib/search";

/** `text` with every occurrence of the search words in a `<mark>`. Plain text when `q` is empty. */
export function Highlighted({ text, q }: { text: string; q?: string | null }) {
  const ranges = q ? highlightRanges(text, q) : [];
  if (ranges.length === 0) return <>{text}</>;
  const parts: React.ReactNode[] = [];
  let at = 0;
  for (const r of ranges) {
    if (r.start > at) parts.push(<Fragment key={`t${at}`}>{text.slice(at, r.start)}</Fragment>);
    parts.push(<mark key={`m${r.start}`}>{text.slice(r.start, r.end)}</mark>);
    at = r.end;
  }
  if (at < text.length) parts.push(<Fragment key={`t${at}`}>{text.slice(at)}</Fragment>);
  return <>{parts}</>;
}
