import { useId, useRef, type KeyboardEvent } from "react";

/** Automatic activation with a single tab stop, wrapped arrows, and Home/End. */
export function Tabs<K extends string>({
  label,
  tabs,
  current,
  panelId,
  idPrefix,
  className = "lib-tabs",
  tabClassName = "lib-tab",
  selectedClassName = "is-current",
  onChange,
}: {
  label: string;
  tabs: ReadonlyArray<readonly [K, string]>;
  current: K | null | undefined;
  /** Use a shared panel ID or map each tab to a panel with an existing ID (undefined: none yet, no `aria-controls`). */
  panelId?: string | ((key: K) => string | undefined);
  /** For individual panels, use `${idPrefix}-panel-${key}`. */
  idPrefix?: string;
  className?: string;
  tabClassName?: string;
  selectedClassName?: string;
  onChange: (key: K) => void;
}) {
  const generatedId = useId();
  const sharedPanelId = typeof panelId === "string" ? panelId : undefined;
  const prefix = idPrefix ?? sharedPanelId ?? generatedId;
  const refs = useRef<Array<HTMLButtonElement | null>>([]);
  const activeIndex = tabs.findIndex(([key]) => key === current);

  function onKeyDown(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    let next: number;
    switch (event.key) {
      case "ArrowRight":
        next = (index + 1) % tabs.length;
        break;
      case "ArrowLeft":
        next = (index - 1 + tabs.length) % tabs.length;
        break;
      case "Home":
        next = 0;
        break;
      case "End":
        next = tabs.length - 1;
        break;
      default:
        return;
    }
    event.preventDefault();
    const option = tabs[next];
    if (!option) return;
    refs.current[next]?.focus();
    onChange(option[0]);
  }

  return (
    <div className={className} role="tablist" aria-label={label}>
      {tabs.map(([key, text], index) => {
        const selected = current === key;
        const panel = typeof panelId === "function" ? panelId(key) : sharedPanelId ?? (idPrefix ? `${idPrefix}-panel-${key}` : undefined);
        return (
          <button
            key={key}
            ref={(element) => { refs.current[index] = element; }}
            type="button"
            role="tab"
            id={`${prefix}-tab-${key}`}
            className={selected ? `${tabClassName} ${selectedClassName}`.trim() : tabClassName}
            aria-selected={selected}
            aria-controls={panel}
            tabIndex={index === Math.max(0, activeIndex) ? 0 : -1}
            onClick={() => onChange(key)}
            onKeyDown={(event) => onKeyDown(event, index)}
          >
            {text}
          </button>
        );
      })}
    </div>
  );
}
