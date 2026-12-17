import { useState, type ReactElement } from "react";
import { Link } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { SetupItemId } from "../../api/types";
import { ErrorText } from "../common";
import { useLoad } from "../../lib/useLoad";
import { useStoredFlag } from "../../lib/useStoredFlag";

/**
 * Where each setup item leads and how it is worded.
 * Kept as a pure function so the wording table can be checked without rendering.
 */
export function setupLabel(id: SetupItemId): { text: string; to: string } {
  switch (id) {
    case "about":
      return { text: "關於你：稱呼、開始任教學年度", to: "/settings#about" };
    case "tags":
      return { text: "我的關鍵字", to: "/settings#keywords" };
    case "card":
      return { text: "我的名片：其他老師點你的名字會看到", to: "/settings#about" };
    case "preferences":
      return { text: "我的備課偏好", to: "/settings/preferences" };
    case "habits":
      return { text: "學習單設計習慣", to: "/settings/preferences" };
  }
}

export function SetupChecklist(): ReactElement | null {
  // Load once per mount. The checklist is only a convenience, so a failed load shows nothing.
  const { data: state, setData: setState } = useLoad(api.setup, undefined, { optional: true });
  const [dismissError, setDismissError] = useState<string | null>(null);
  // Closed until she opens it (#566): it is all optional, and the page is for preparing. Remembered per device.
  const [open, setOpen] = useStoredFlag("manna.setup.open", false);

  const dismiss = () => {
    api.setSetupDismissed(true)
      .then((next) => {
        setState(next);
        setDismissError(null);
      })
      .catch((err) => setDismissError(errorMessage(err)));
  };

  if (state === null || state.dismissed) return null;
  const total = state.items.length;
  const done = state.items.filter((item) => item.done).length;
  // Nothing left to do, or nothing to do at all: the checklist would only be noise.
  if (total === 0 || done === total) return null;

  return (
    <section className="home-card setup-checklist" aria-labelledby="setup-checklist-title">
      <div className="setup-checklist-head">
        <h2 id="setup-checklist-title">完成設定</h2>
        <p className="setup-checklist-progress">
          已完成 {done}／{total}
        </p>
        <button
          type="button"
          className="text-link is-plain"
          aria-expanded={open}
          aria-controls="setup-checklist-body"
          onClick={() => setOpen(!open)}
        >
          {open ? "收起" : "展開"}
        </button>
      </div>
      {open && (
        <div id="setup-checklist-body" className="setup-checklist-body">
          <p className="field-hint">這些都是選填，有空再設定就好。</p>
          <ol className="setup-checklist-items">
            {state.items.map((item) => {
              const label = setupLabel(item.id);
              return (
                <li key={item.id} className={item.done ? "is-done" : undefined}>
                  {item.done ? (
                    <>
                      {/* Screen readers still hear what is finished; sighted users do not need the prefix. */}
                      <span className="sr-only">已完成：</span>
                      {label.text}
                    </>
                  ) : (
                    <Link to={label.to}>{label.text}</Link>
                  )}
                </li>
              );
            })}
          </ol>
          <button type="button" className="text-link is-plain" onClick={dismiss}>
            不用了
          </button>
          <ErrorText message={dismissError} />
        </div>
      )}
    </section>
  );
}
