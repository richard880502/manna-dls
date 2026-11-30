import type { WsLevel } from "../../api/types";
import { LEVEL_LABEL, toggleIn } from "../../lib/worksheet";

export function LevelChips({
  name,
  all,
  value,
  disabled,
  onChange,
}: {
  name: string;
  all: WsLevel[];
  value: WsLevel[];
  disabled: boolean;
  onChange: (next: WsLevel[]) => void;
}) {
  if (all.length < 2) return null;
  // The last version cannot be unticked: in none of them, the question (or scaffold) would vanish
  // from every tab with no way to get it back. 刪除 is the way to remove it.
  const shownIn = all.filter((l) => value.includes(l));
  return (
    <span className="ws-levels" role="group" aria-label={`${name}出現的版本`}>
      {all.map((level) => {
        const last = shownIn.length === 1 && shownIn[0] === level;
        return (
          <label key={level} title={last ? "至少要留在一個版本；不要了請按「刪除」。" : undefined}>
            <input
              type="checkbox"
              checked={value.includes(level)}
              disabled={disabled || last}
              aria-label={`${name}出現在${LEVEL_LABEL[level]}`}
              onChange={() => onChange(toggleIn(value, level, all))}
            />
            <span>{LEVEL_LABEL[level]}</span>
          </label>
        );
      })}
    </span>
  );
}
