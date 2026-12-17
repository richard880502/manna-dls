import { useEffect, useId, useRef, useState } from "react";
import { useNavigate } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { SearchItem } from "../../api/types";
import {
  SEARCH_GROUPS,
  foldIntoPreps,
  isApplePlatform,
  prepSubtitle,
  searchConfig,
  searchSubtitle,
  shortcutHint,
} from "../../lib/globalSearch";
import { Dialog } from "../Dialog";
import { Icon } from "../Icon";
import { Highlighted } from "../search/Highlighted";

type State =
  | { phase: "idle" }
  | { phase: "loading" }
  | { phase: "error"; message: string }
  | { phase: "done"; query: string; items: SearchItem[] };

const UNTITLED = "（未命名）";

/** The results in group order: what arrow keys walk through, top to bottom. */
function inGroups(items: SearchItem[]) {
  return SEARCH_GROUPS.map((g) => ({ ...g, items: items.filter((i) => i.kind === g.kind) })).filter(
    (g) => g.items.length > 0,
  );
}

function Palette({ onClose }: { onClose: () => void }) {
  const navigate = useNavigate();
  const ids = useId();
  const [text, setText] = useState("");
  const [state, setState] = useState<State>({ phase: "idle" });
  const [active, setActive] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);

  // Typing rests, then asks; an answer that is no longer the latest is dropped.
  useEffect(() => {
    const q = text.trim();
    if (q === "") return undefined;
    let current = true;
    const timer = window.setTimeout(() => {
      setState({ phase: "loading" });
      api
        .search(q, 20)
        .then((r) => {
          if (!current) return;
          setActive(0);
          setState({ phase: "done", query: q, items: r.items });
        })
        .catch((e: unknown) => {
          if (current) setState({ phase: "error", message: errorMessage(e) });
        });
    }, searchConfig.debounceMs);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [text]);

  const q = text.trim();
  // The results belong to one query: once the box has moved on (the debounce is still pending)
  // they are shown as loading, so Enter cannot open a result of the previous query.
  const shown: State =
    q === ""
      ? { phase: "idle" }
      : state.phase === "done" && state.query !== q
        ? { phase: "loading" }
        : state;
  // A worksheet made in a 備課 that is also a result is folded into that row (#597).
  const folded = foldIntoPreps(shown.phase === "done" ? shown.items : []);
  const groups = inGroups(folded.items);
  const flat = groups.flatMap((g) => g.items);
  const optionId = (item: SearchItem) => `${ids}-${item.kind}-${item.id}`;
  const activeItem = flat[active];

  useEffect(() => {
    if (!activeItem) return;
    document.getElementById(`${ids}-${activeItem.kind}-${activeItem.id}`)?.scrollIntoView?.({ block: "nearest" });
  }, [activeItem, ids]);

  const open = (item: SearchItem) => {
    onClose();
    navigate(item.url);
  };

  const onKeyDown = (event: React.KeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (flat.length === 0) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      setActive((i) => (i + step + flat.length) % flat.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (activeItem) open(activeItem);
    }
  };

  return (
    <Dialog title="搜尋" onClose={onClose} className="search-palette" initialFocus=".search-palette-input">
      <div className="search-palette-box">
        <Icon name="search" className="search-palette-icon" />
        <input
          className="search-palette-input"
          type="search"
          role="combobox"
          aria-label="搜尋我的單元、學習單、備課與教材"
          aria-expanded={flat.length > 0}
          aria-controls={`${ids}-list`}
          aria-activedescendant={activeItem ? optionId(activeItem) : undefined}
          aria-autocomplete="list"
          autoComplete="off"
          maxLength={200}
          placeholder="搜尋單元、學習單、備課、教材"
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={onKeyDown}
        />
      </div>
      <div className="search-palette-results" id={`${ids}-list`} role="listbox" aria-label="搜尋結果" ref={listRef}>
        {groups.map((group) => (
          <div key={group.kind} role="group" aria-labelledby={`${ids}-g-${group.kind}`}>
            <div className="search-palette-group" id={`${ids}-g-${group.kind}`}>
              {group.label}
            </div>
            {group.items.map((item) => {
              const subtitle =
                item.kind === "prep_session" ? prepSubtitle(folded.made.get(item.id)) : searchSubtitle(item);
              return (
                <div
                  key={`${item.kind}-${item.id}`}
                  id={optionId(item)}
                  role="option"
                  aria-selected={item === activeItem}
                  className={`search-palette-item${item === activeItem ? " is-active" : ""}`}
                  onMouseMove={() => setActive(flat.indexOf(item))}
                  onMouseDown={(e) => e.preventDefault()}
                  tabIndex={-1}
                  onClick={() => open(item)}
                  onKeyDown={(e) => e.key === "Enter" && open(item)}
                >
                  <span className="search-palette-title">
                    <Highlighted text={item.title.trim() || UNTITLED} q={q} />
                  </span>
                  {subtitle && <span className="search-palette-sub">{subtitle}</span>}
                  {item.snippet && (
                    <span className="search-palette-snippet">
                      <Highlighted text={item.snippet} q={q} />
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        ))}
      </div>
      <p className="search-palette-note" role="status">
        {shown.phase === "idle" && "輸入關鍵字，找你自己的單元、學習單、備課和教材。"}
        {shown.phase === "loading" && "搜尋中…"}
        {shown.phase === "error" && shown.message}
        {shown.phase === "done" && flat.length === 0 && `找不到符合「${q}」的內容。`}
      </p>
      <p className="search-palette-keys" aria-hidden="true">
        ↑↓ 選擇　Enter 開啟　Esc 關閉
      </p>
    </Dialog>
  );
}

/**
 * 搜尋 ⌘K: the sidebar's search entry. The button (「搜尋」 with the shortcut) and the shortcut
 * itself (⌘K, Ctrl K) open a palette that searches the teacher's own units, worksheets, prep
 * sessions, materials and templates (GET /api/search); Enter opens the highlighted result.
 * `compact` shows only the icon (the folded sidebar).
 */
export function SearchPalette({ compact = false, className }: { compact?: boolean; className?: string }) {
  const [open, setOpen] = useState(false);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.altKey || event.shiftKey || event.key.toLowerCase() !== "k") return;
      // ⌘K on Apple devices, Ctrl K elsewhere: on macOS Ctrl K is "delete to end of line" in a
      // text field, so it is left alone there.
      if (!(isApplePlatform() ? event.metaKey : event.ctrlKey)) return;
      // Another dialog is open: the palette must not stack on top of it (Esc would close both).
      if (!open && document.querySelector('[aria-modal="true"]')) return;
      event.preventDefault();
      setOpen(true);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open]);

  return (
    <>
      <button
        type="button"
        className={`search-entry${compact ? " is-compact" : ""}${className ? ` ${className}` : ""}`}
        aria-haspopup="dialog"
        aria-keyshortcuts="Meta+K Control+K"
        aria-label={compact ? "搜尋" : undefined}
        onClick={() => setOpen(true)}
      >
        <Icon name="search" />
        {!compact && (
          <>
            <span className="search-entry-label">搜尋</span>
            <kbd className="search-entry-key">{shortcutHint()}</kbd>
          </>
        )}
      </button>
      {open && <Palette onClose={() => setOpen(false)} />}
    </>
  );
}
