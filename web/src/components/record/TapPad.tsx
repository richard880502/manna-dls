import { runTime } from "../../lib/runs";
import { clockWithSeconds } from "../../lib/time";
import type { Polarity } from "../../api/types";
import { POLARITY_LABELS } from "../../lib/labels";
import type { ViewEvent } from "../../lib/recordQueue";
import { GoodIcon, StuckIcon } from "./RecordIcons";

interface TapPadProps {
  onTap: (polarity: Polarity) => void;
  onUndo: () => void;
  lastEvent: ViewEvent | null;
  disabled?: boolean;
  compact?: boolean;
  startedAt?: string;
}

/** The two big bookmark buttons (有好事／有問題) and 「復原上一筆」. Never blocked by anything else. */
export function TapPad({ onTap, onUndo, lastEvent, disabled = false, compact = false, startedAt }: TapPadProps) {
  const iconSize = compact ? 40 : 48;
  const lastTime = lastEvent && (startedAt
    ? runTime(Date.parse(lastEvent.device_ts) - Date.parse(startedAt))
    : clockWithSeconds(lastEvent.device_ts));
  return (
    <div className={`tap-area${compact ? " is-compact" : ""}`}>
      <div className="tap-pad">
        <button type="button" className="tap-button tap-good" onClick={() => onTap("good")} disabled={disabled}>
          <GoodIcon size={iconSize} />
          <span className="tap-caption">{POLARITY_LABELS.good}</span>
          {!compact && <small aria-hidden="true">這裡進行得不錯</small>}
        </button>
        <button type="button" className="tap-button tap-stuck" onClick={() => onTap("stuck")} disabled={disabled}>
          <StuckIcon size={iconSize} />
          <span className="tap-caption">{POLARITY_LABELS.stuck}</span>
          {!compact && <small aria-hidden="true">這裡學生有困難</small>}
        </button>
      </div>
      <div className="tap-status">
        <span aria-live="polite">
          {lastEvent
            ? `已記下：${POLARITY_LABELS[lastEvent.polarity]} ${lastTime}`
            : "按一下就記下時間"}
        </span>
        <button type="button" className="ghost-button small-button" onClick={onUndo} disabled={!lastEvent}>
          復原上一筆
        </button>
      </div>
    </div>
  );
}
