import { useEffect, useRef } from "react";
import type { ExamReference } from "../../api/types";

export const REFERENCES_LABEL = "參考資料";

/**
 * 「參考資料：」 and one button for each file that goes with the exam paper (#676). The page shows
 * the pressed one in its material panel (`id="material-viewer"`), over a design it leaves as it is.
 */
export function ExamReferences({
  references,
  open,
  onToggle,
}: {
  references: ExamReference[] | undefined;
  /** The material the panel shows (null: closed). */
  open: number | null;
  onToggle: (materialId: number) => void;
}) {
  const pressed = useRef<HTMLButtonElement | null>(null);
  const shown = useRef<number | null>(open);
  // The panel closed and took the focus with it: it goes back to the button that opened it.
  useEffect(() => {
    const before = shown.current;
    shown.current = open;
    if (open === null && before !== null && document.activeElement === document.body) pressed.current?.focus();
  }, [open]);

  if (!references || references.length === 0) return null;
  return (
    <p className="quiet-note exam-references">
      <span>{REFERENCES_LABEL}：</span>
      {references.map((r) => (
        <button
          // One file can be both 評分原則 and 答案.
          key={`${r.kind}-${r.id}`}
          type="button"
          className="text-link is-plain"
          aria-label={`${r.label}「${r.title}」`}
          title={r.title}
          aria-expanded={open === r.id}
          aria-controls="material-viewer"
          onClick={(event) => {
            pressed.current = event.currentTarget;
            onToggle(r.id);
          }}
        >
          {r.label}
        </button>
      ))}
    </p>
  );
}
