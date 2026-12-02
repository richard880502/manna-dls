import type { SearchMatch } from "../../api/types";
import { Highlighted } from "./Highlighted";

/**
 * 「內文：…」 under a title: the passage of the full text where the search words were found; 「內容相近：…」
 * when the card is there by similarity of meaning (`similar`) and the passage is the closest one.
 */
export function MatchNote({ match, q, className }: { match?: SearchMatch | null; q?: string | null; className?: string }) {
  if (!match?.snippet) return null;
  return (
    <p className={`match-note${className ? ` ${className}` : ""}`}>
      <span className="match-note-label">{match.fields.includes("similar") ? "內容相近：" : "內文："}</span>
      <Highlighted text={match.snippet} q={q} />
    </p>
  );
}
