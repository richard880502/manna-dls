import { useId, useState } from "react";
import type { WsOutput, WsPictureAsk, WsPicturePlace } from "../../api/types";
import { PICTURE_PLACEHOLDER, PICTURE_WHAT_MAX, asksFor, placeLabel } from "../../lib/pictureAsks";
import { Chip } from "./Chips";

/**
 * 需要配圖: one tick box per part of the sheet, and under them a box for what each ticked part's
 * picture should show. Asks for places this output does not have are passed through untouched.
 */
export function PictureAsks({
  output,
  value,
  onChange,
  disabled = false,
}: {
  output: WsOutput;
  value: readonly WsPictureAsk[];
  onChange: (next: WsPictureAsk[]) => void;
  disabled?: boolean;
}) {
  const id = useId();
  /** The words of places unticked while this is open: ticking again brings them back. */
  const [kept, setKept] = useState<Partial<Record<WsPicturePlace, string>>>({});
  const places = asksFor(output);
  const askOf = (place: WsPicturePlace) => value.find((a) => a.place === place);

  /** `place` with these words (null: unticked), the list staying in the sheet's order. */
  const set = (place: WsPicturePlace, what: string | null) => {
    const order: WsPicturePlace[] = ["warmup", "tasks", "exit_ticket"];
    onChange(
      order.flatMap((p) => {
        if (p !== place) return askOf(p) ?? [];
        return what === null ? [] : [{ place: p, what }];
      }),
    );
  };

  return (
    <div role="group" aria-label="需要配圖">
      <div className="ws-chips">
        {places.map((place) => (
          <Chip
            key={place}
            label={placeLabel(place, output)}
            checked={!!askOf(place)}
            starred={false}
            disabled={disabled}
            onChange={() => {
              const ask = askOf(place);
              if (ask) setKept((k) => ({ ...k, [place]: ask.what }));
              set(place, ask ? null : (kept[place] ?? ""));
            }}
          />
        ))}
      </div>
      {places.map((place) => {
        const ask = askOf(place);
        if (!ask) return null;
        return (
          <div key={place} className="picture-ask">
            <label htmlFor={`${id}-${place}`}>{placeLabel(place, output)}要畫什麼（可以不寫）</label>
            <input
              id={`${id}-${place}`}
              type="text"
              maxLength={PICTURE_WHAT_MAX}
              value={ask.what}
              placeholder={PICTURE_PLACEHOLDER[place]}
              disabled={disabled}
              onChange={(e) => set(place, e.target.value)}
            />
          </div>
        );
      })}
    </div>
  );
}
