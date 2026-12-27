import type { MemoryCandidate } from "../../api/types";

export function HabitPreview({ items, note, replacedText, confirmLabel = "確認", busy, onAccept, onReject }: {
  items: MemoryCandidate[];
  note: string | null;
  /** The sentence of the habit a candidate would replace, or null. */
  replacedText: (c: MemoryCandidate) => string | null;
  confirmLabel?: string;
  busy: boolean;
  onAccept: (c: MemoryCandidate, keepBoth: boolean) => void;
  onReject: (c: MemoryCandidate) => void;
}) {
  if (items.length === 0) return null;
  const many = items.length > 1;
  const suffix = (c: MemoryCandidate) => (many ? <span className="sr-only">：{c.statement}</span> : null);
  return (
    <div className="memory-preview" role="region" aria-label="確認這個習慣">
      <p className="memory-preview-label">
        {many ? `Manna 整理成 ${items.length} 個習慣，請一個一個確認：` : "Manna 整理成這一句："}
      </p>
      <ul className="memory-preview-list">
        {items.map((c) => {
          const replaced = replacedText(c);
          const similar = replaced !== null && c.kind === "custom";
          return (
            <li key={c.id}>
              <p className="memory-preview-statement">{c.statement}</p>
              {replaced !== null && (
                <p className="field-hint">
                  {similar ? `和這個習慣很像：${replaced}` : `會取代原本的：${replaced}`}
                </p>
              )}
              <div className="memory-preview-actions">
                {similar ? (
                  <>
                    <button type="button" className="secondary-button" disabled={busy} onClick={() => onAccept(c, false)}>
                      取代舊的{suffix(c)}
                    </button>
                    <button type="button" className="secondary-button" disabled={busy} onClick={() => onAccept(c, true)}>
                      兩個都留{suffix(c)}
                    </button>
                  </>
                ) : (
                  <button type="button" className="primary-button" disabled={busy} onClick={() => onAccept(c, false)}>
                    {confirmLabel}
                    {suffix(c)}
                  </button>
                )}
                <button type="button" className="text-link is-plain" disabled={busy} onClick={() => onReject(c)}>
                  不要這句{suffix(c)}
                </button>
              </div>
            </li>
          );
        })}
      </ul>
      {note !== null && <p className="field-hint">{note}</p>}
    </div>
  );
}
