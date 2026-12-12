/** 收藏 on a tile, the preview or a resource: pressed when saved, and quiet while a change is on its way. */
export function SaveButton({ card, busy, onToggle }: { card: { saved: boolean }; busy: boolean; onToggle: () => void }) {
  return (
    <button
      type="button"
      className="secondary-button"
      aria-pressed={card.saved}
      aria-disabled={busy || undefined}
      onClick={() => {
        if (!busy) onToggle();
      }}
    >
      收藏
    </button>
  );
}
