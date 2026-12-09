import { useEffect, useState, type KeyboardEvent, type ReactElement } from "react";
import { api, errorMessage } from "../../api/client";
import { MAX_TAG_CHARS, MAX_TAGS, type TeacherTag } from "../../api/types";
import { ErrorText, Loading } from "../common";
import type { KeywordsOnCard } from "./myCard";
import { WhoSees } from "./ProfileRow";

/** Shown as one-click starters, so an empty set is not a blank page. */
export const KEYWORD_EXAMPLES: readonly string[] = ["高二英文", "技高", "閱讀理解", "學測作文"];

/**
 * 我的關鍵字 as chips: saved at once on every add or remove (like the sidebar's). With `card` (the
 * community is on and her card has loaded) each chip also says who sees it, 只有我 or 其他老師 (on
 * her card), and switching saves at once too (#339).
 */
export function KeywordsEditor(props: {
  onChange?: (tags: TeacherTag[]) => void;
  card?: KeywordsOnCard | null;
  /** The new keyword's box, for 個人設定's 加上關鍵字 to lead to. */
  inputId?: string;
}): ReactElement {
  const { onChange, card = null, inputId } = props;

  // null means "not loaded yet": we must never save a partial set on top of the real one.
  const [tags, setTags] = useState<TeacherTag[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let alive = true;
    api
      .myTags()
      .then((res) => {
        if (!alive) return;
        setTags(res.tags);
        setLoadError(null);
      })
      .catch((err) => {
        if (!alive) return;
        setTags(null);
        setLoadError(errorMessage(err));
      });
    return () => {
      alive = false;
    };
  }, [reloadKey]);

  async function save(next: string[]) {
    if (tags === null) return;
    setBusy(true);
    setError(null);
    try {
      const res = await api.saveMyTags(next);
      setTags(res.tags);
      setDraft("");
      onChange?.(res.tags);
      // The sidebar keeps its own copy of the tags, so tell it to refresh.
      window.dispatchEvent(new Event("manna:tags-changed"));
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  function add(label: string) {
    if (tags === null) return;
    const trimmed = label.trim();
    if (!trimmed) return;
    if (tags.length >= MAX_TAGS) return;
    if (tags.some((tag) => tag.label.toLowerCase() === trimmed.toLowerCase())) {
      setError("這個關鍵字已經有了。");
      return;
    }
    void save([...tags.map((tag) => tag.label), trimmed]);
  }

  function remove(id: number) {
    if (tags === null) return;
    setError(null);
    void save(
      tags
        .filter((tag) => tag.id !== id)
        .map((tag) => tag.label),
    );
  }

  async function toggleOnCard(id: number, on: boolean) {
    if (card === null) return;
    setBusy(true);
    setError(null);
    try {
      await card.setOnCard(id, on);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key !== "Enter") return;
    // Enter while the IME is composing only confirms the candidate; it must not add a tag.
    if (event.nativeEvent.isComposing) return;
    event.preventDefault();
    add(draft);
  }

  const known = tags !== null;
  const full = known && tags.length >= MAX_TAGS;
  const examples = known
    ? KEYWORD_EXAMPLES.filter(
        (label) => !tags.some((tag) => tag.label.toLowerCase() === label.toLowerCase()),
      )
    : [];

  return (
    <section className="keywords-editor" aria-label="我的關鍵字">
      {loadError ? (
        <>
          <ErrorText message={loadError} />
          <button
            type="button"
            className="text-link is-plain"
            onClick={() => setReloadKey((n) => n + 1)}
          >
            重試
          </button>
        </>
      ) : null}

      {!known && !loadError ? <Loading label="載入關鍵字…" /> : null}

      {known && tags.length === 0 ? (
        <p className="field-hint">
          還沒有關鍵字。寫下你教的年級、科目或在意的事，例如「高二英文」。
        </p>
      ) : null}

      {known && tags.length > 0 ? (
        <ul aria-label="我的關鍵字">
          {tags.map((tag) => (
            <li className="keyword-chip" key={tag.id}>
              <span>{tag.label}</span>
              {card ? (
                <WhoSees
                  compact
                  what={tag.label}
                  value={card.isOnCard(tag.id) ? "others" : "me"}
                  disabled={busy}
                  onChange={(next) => void toggleOnCard(tag.id, next === "others")}
                />
              ) : null}
              <button
                type="button"
                aria-label={`移除「${tag.label}」`}
                disabled={busy}
                onClick={() => remove(tag.id)}
              >
                ×
              </button>
            </li>
          ))}
        </ul>
      ) : null}

      <div className="keyword-add">
        <input
          id={inputId}
          className="text-input"
          aria-label="新的關鍵字"
          value={draft}
          maxLength={MAX_TAG_CHARS}
          placeholder={`例如：高二英文（${MAX_TAG_CHARS} 字內）`}
          disabled={!known || full || busy}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={onKeyDown}
        />
        <button
          type="button"
          className="secondary-button"
          disabled={!known || full || busy || !draft.trim()}
          onClick={() => add(draft)}
        >
          新增
        </button>
      </div>

      {full ? <p className="field-hint">最多 {MAX_TAGS} 個，先移除一個再新增。</p> : null}

      <ErrorText message={error} />

      {known && examples.length > 0 ? (
        <p className="field-hint keyword-examples">
          例子：
          {examples.map((label) => (
            <button
              key={label}
              type="button"
              className="secondary-button is-small"
              disabled={busy || full}
              onClick={() => add(label)}
            >
              {label}
            </button>
          ))}
        </p>
      ) : null}
    </section>
  );
}
