import { STICKERS, stickerOf } from "../../lib/stickers";

/** One round sticker face (decorative: the label is the text inside it). */
export function StickerFace({ sticker, small }: { sticker: string; small?: boolean }) {
  const kind = stickerOf(sticker);
  if (!kind) return null;
  return <span className={`com-sticker is-${kind.tone}${small ? " is-small" : ""}`}>{kind.label}</span>;
}

/**
 * The preset stickers as a row of toggle buttons: pick one to give it, pick another to change it,
 * pick the chosen one again to take it back. Nothing is typed; the author sees which stickers she
 * got and how many of each, never who gave them.
 */
export function StickerRow({
  current,
  busy,
  onPick,
  onClear,
  label = "送一張貼紙給作者",
}: {
  current: string | null;
  busy: boolean;
  onPick: (sticker: string) => void;
  onClear: () => void;
  label?: string;
}) {
  return (
    <div className="com-stickers" role="group" aria-label={label}>
      {STICKERS.map((s) => (
        <button
          key={s.key}
          type="button"
          className={`com-sticker-pick is-${s.tone}`}
          aria-pressed={current === s.key}
          aria-disabled={busy || undefined}
          onClick={() => {
            if (busy) return;
            if (current === s.key) onClear();
            else onPick(s.key);
          }}
        >
          {s.label}
        </button>
      ))}
    </div>
  );
}
