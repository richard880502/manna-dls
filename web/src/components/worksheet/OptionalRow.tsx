import { useEffect, useRef, useState, type ComponentProps } from "react";
import { SheetText } from "./SheetText";

/**
 * One titled line under a question (a hint, a frame, 怎麼開始, 怎麼分享). Empty, it takes no room:
 * 「＋ 加…」 opens the box (#573). It stays open once opened or typed in, so clearing it to rewrite
 * does not take the box away mid-edit; only 刪除 closes it.
 */
export function OptionalRow({
  title,
  name = title,
  no,
  value,
  placeholder,
  disabled,
  onChange,
  always = false,
  offer = false,
  removable = false,
  className = "",
  polish,
  note,
}: {
  /** The words beside the box. */
  title: string;
  /** What 加 and 刪除 call it, when the title says more. */
  name?: string;
  no: number;
  value: string;
  placeholder: string;
  disabled: boolean;
  onChange: (text: string) => void;
  /** Shown even while empty. */
  always?: boolean;
  /** 「＋ 加…」 is offered while it is not shown. */
  offer?: boolean;
  removable?: boolean;
  className?: string;
  polish?: ComponentProps<typeof SheetText>["polish"];
  note?: ComponentProps<typeof SheetText>["note"];
}) {
  const [open, setOpen] = useState(false);
  const focus = useRef(false);
  const row = useRef<HTMLDivElement>(null);
  const filled = value.trim() !== "";
  useEffect(() => {
    if (!open || !focus.current) return;
    focus.current = false;
    row.current?.querySelector("textarea")?.focus();
  }, [open]);

  if (!always && !filled && !open) {
    return offer ? (
      <p className="ws-add-frame-row">
        <button
          type="button"
          className="text-link is-plain ws-add-frame"
          disabled={disabled}
          aria-label={`加${name} ${no}`}
          lang="zh-Hant"
          onClick={() => {
            focus.current = true;
            setOpen(true);
          }}
        >
          ＋ 加{name}
        </button>
      </p>
    ) : null;
  }
  return (
    <div ref={row} className={`ws-hint ${className}`} lang="zh-Hant">
      <span>{title}</span>
      <SheetText
        label={`${title} ${no}`}
        polish={polish}
        note={note}
        value={value}
        placeholder={placeholder}
        disabled={disabled}
        onChange={(text) => {
          setOpen(true);
          onChange(text);
        }}
      />
      {removable && filled && (
        <button
          type="button"
          className="text-link is-plain"
          disabled={disabled}
          aria-label={`刪除${name} ${no}`}
          onClick={() => {
            onChange("");
            setOpen(false);
          }}
        >
          刪除
        </button>
      )}
    </div>
  );
}
