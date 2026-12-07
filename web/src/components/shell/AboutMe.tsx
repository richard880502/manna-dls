import { useEffect, useId, useRef, useState } from "react";
import { Link } from "react-router";
import { api, errorMessage } from "../../api/client";
import { MAX_TAG_CHARS, MAX_TAGS, type TeacherTag } from "../../api/types";
import { useStoredFlag } from "../../lib/useStoredFlag";
import { Icon } from "../Icon";

const FOLD_KEY = "manna.aboutMe.open";

/**
 * 我的關鍵字 (named 關於我 before #278): the teacher's own labels (「高二英文」「學測作文」), at most four, shown only to her. A
 * collapsible group with ＋ to add one (type, Enter) and × on each chip to remove it. Every change
 * saves the whole set (PUT /api/me/tags).
 */
export function AboutMe({ className }: { className?: string }) {
  const ids = useId();
  const [open, setOpen] = useStoredFlag(FOLD_KEY, true);
  const [tags, setTags] = useState<TeacherTag[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reload, setReload] = useState(0);
  const addRef = useRef<HTMLButtonElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let current = true;
    api
      .myTags()
      .then((r) => current && setTags(r.tags))
      // A failed load leaves `tags` null: ＋ stays disabled, so nothing can PUT a partial set.
      .catch((e: unknown) => current && setError(errorMessage(e)));
    return () => {
      current = false;
    };
  }, [reload]);

  useEffect(() => {
    if (adding) inputRef.current?.focus();
  }, [adding]);

  // 個人設定 and the welcome steps edit the same set (#313 B): read it again when they say so.
  useEffect(() => {
    const again = () => setReload((n) => n + 1);
    window.addEventListener("manna:tags-changed", again);
    return () => window.removeEventListener("manna:tags-changed", again);
  }, []);

  const full = (tags?.length ?? 0) >= MAX_TAGS;

  const save = async (labels: string[]): Promise<boolean> => {
    // Never PUT while the current set is unknown: that would replace it with a partial one.
    if (tags === null) return false;
    setBusy(true);
    setError(null);
    try {
      setTags((await api.saveMyTags(labels)).tags);
      return true;
    } catch (e) {
      setError(errorMessage(e));
      return false;
    } finally {
      setBusy(false);
    }
  };

  const stopAdding = () => {
    setAdding(false);
    setText("");
  };

  const add = async () => {
    const label = text.trim();
    if (label === "") return stopAdding();
    if (tags?.some((t) => t.label.toLowerCase() === label.toLowerCase())) {
      setError("這個標籤已經有了。");
      return;
    }
    if (await save([...(tags ?? []).map((t) => t.label), label])) {
      stopAdding();
      addRef.current?.focus();
    }
  };

  const remove = async (tag: TeacherTag) => {
    if (await save((tags ?? []).filter((t) => t.id !== tag.id).map((t) => t.label))) addRef.current?.focus();
  };

  return (
    <section className={`about-me${className ? ` ${className}` : ""}`} aria-labelledby={`${ids}-title`}>
      <div className="about-me-head">
        <button
          type="button"
          className="about-me-toggle"
          aria-expanded={open}
          aria-controls={`${ids}-body`}
          onClick={() => setOpen(!open)}
        >
          <Icon name="chevron" className={`about-me-chevron${open ? "" : " is-folded"}`} />
          <span id={`${ids}-title`}>我的關鍵字</span>
        </button>
        <button
          type="button"
          className="about-me-add"
          ref={addRef}
          aria-label="新增標籤"
          aria-describedby={full ? `${ids}-full` : undefined}
          disabled={full || busy || tags === null}
          title={full ? `最多 ${MAX_TAGS} 個標籤` : "新增標籤"}
          onClick={() => {
            setOpen(true);
            setAdding(true);
          }}
        >
          ＋
        </button>
      </div>
      <div id={`${ids}-body`} hidden={!open}>
        {tags !== null && tags.length > 0 && (
          <ul className="about-me-tags" aria-label="我的標籤">
            {tags.map((tag) => (
              <li key={tag.id} className="about-me-tag">
                <span># {tag.label}</span>
                <button
                  type="button"
                  className="about-me-remove"
                  aria-label={`移除標籤「${tag.label}」`}
                  disabled={busy}
                  onClick={() => void remove(tag)}
                >
                  ×
                </button>
              </li>
            ))}
          </ul>
        )}
        {adding && !full && (
          <input
            ref={inputRef}
            className="about-me-input"
            type="text"
            aria-label="新標籤"
            placeholder={`例如：高二英文（${MAX_TAG_CHARS} 字內）`}
            maxLength={MAX_TAG_CHARS}
            value={text}
            disabled={busy}
            onChange={(e) => {
              setText(e.target.value);
              setError(null);
            }}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Enter") {
                e.preventDefault();
                void add();
              } else if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                stopAdding();
                addRef.current?.focus();
              }
            }}
            onBlur={() => text.trim() === "" && !busy && stopAdding()}
          />
        )}
        {tags !== null && tags.length === 0 && !adding && (
          <p className="about-me-empty">按 ＋ 寫下你教的年級、科目或在意的事。</p>
        )}
        {full && (
          <p className="about-me-hint" id={`${ids}-full`}>
            最多 {MAX_TAGS} 個，先移除一個再新增。
          </p>
        )}
        <p className="about-me-more">
          <Link to="/settings#keywords">在個人設定編輯</Link>
        </p>
        {error && (
          <p className="about-me-error" role="alert">
            {error}
          </p>
        )}
        {tags === null && error && (
          <button
            type="button"
            className="text-link is-plain"
            onClick={() => {
              setError(null);
              setReload((n) => n + 1);
            }}
          >
            重試
          </button>
        )}
      </div>
    </section>
  );
}
