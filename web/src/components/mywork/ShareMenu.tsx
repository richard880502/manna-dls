import { useId } from "react";
import type { WorksheetSummary } from "../../api/types";
import { Icon } from "../Icon";
import { usePopover } from "../Popover";

/** One worksheet a session made, with the name the session page gives it. */
export interface ShareChoice {
  worksheet: WorksheetSummary;
  label: string;
}

/** 分享 on a card with several worksheets: the button says which are shared, the menu picks one. */
export function ShareMenu({
  title,
  choices,
  busy,
  onPick,
}: {
  title: string;
  choices: ShareChoice[];
  busy: boolean;
  onPick: (worksheetId: number) => void;
}) {
  const ids = useId();
  const { open, toggle, close, rootRef, triggerRef, onBlur } = usePopover();
  const shared = choices.filter((c) => c.worksheet.shared);
  const [first] = shared;
  const text = !first ? "分享" : shared.length === 1 ? `已分享：${first.label}` : `已分享 ${shared.length} 份`;
  return (
    <div className="popover-root share-pick" ref={rootRef} onBlur={onBlur}>
      <button
        ref={triggerRef}
        type="button"
        className="secondary-button small-button"
        aria-expanded={open}
        aria-controls={`${ids}-sheets`}
        aria-label={`${text}（${title}）：選要分享的學習單`}
        aria-disabled={busy || undefined}
        onClick={toggle}
      >
        {text}
        <Icon name="chevron" />
      </button>
      {open && (
        <div
          className="popover lib-more-popover share-pick-popover"
          id={`${ids}-sheets`}
          role="group"
          aria-label="要分享哪一份學習單"
        >
          {choices.map((c) => (
            <button
              key={c.worksheet.id}
              type="button"
              className="popover-item"
              onClick={() => {
                // Focus goes back to the trigger first, so the dialog returns focus there when it closes.
                close();
                triggerRef.current?.focus();
                onPick(c.worksheet.id);
              }}
            >
              {`${c.label}：${c.worksheet.title || "未命名的學習單"}`}
              {c.worksheet.shared ? "（已分享）" : ""}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
