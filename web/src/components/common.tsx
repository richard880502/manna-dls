import type { ReactNode } from "react";
import type { AiStatus } from "../api/types";
import { useApp } from "../context/AppContext";
import { AI_STATUS_FALLBACK } from "../lib/labels";

export function DemoBanner() {
  const { config } = useApp();
  if (!config?.demo_mode) return null;
  return (
    <div className="demo-banner" role="status">
      <span className="demo-banner-icon" aria-hidden="true">!</span>
      示範環境：請勿輸入真實教師或學生資料
    </div>
  );
}


/** The button under a list that has more pages. */
export function ShowMoreButton({ busy, disabled = busy, onMore }: { busy: boolean; disabled?: boolean; onMore: () => void }) {
  return (
    <p className="lib-more">
      <button type="button" className="secondary-button" disabled={disabled} onClick={onMore}>
        {busy ? "載入中…" : "顯示更多"}
      </button>
    </p>
  );
}

export function ErrorText({ message }: { message: string | null | undefined }) {
  if (!message) return null;
  return (
    <p className="error-text" role="alert">
      {message}
    </p>
  );
}

/** Retry only the failed read. Mutations keep their own confirmation and recovery UI. */
export function LoadError({ message, retry }: { message: string; retry: () => void }) {
  return (
    <div className="load-error">
      <ErrorText message={message} />
      <button type="button" className="secondary-button small-button" onClick={retry}>
        再試一次
      </button>
    </div>
  );
}

export function Notice({ children, tone = "info" }: { children: ReactNode; tone?: "info" | "success" | "warn" }) {
  return <div className={`notice notice-${tone}`}>{children}</div>;
}

/** Message for an AI result that was not shown (blocked / timeout / error / disabled). */
export function AiStatusMessage({ status, message }: { status: AiStatus; message: string | null }) {
  if (status === "shown") return null;
  return (
    <div className={`ai-status ai-status-${status}`} role="status">
      {message || AI_STATUS_FALLBACK[status]}
    </div>
  );
}

export function AiUnavailableNote() {
  return <p className="ai-unavailable">AI 功能目前未開放，你可以繼續手動完成所有步驟。</p>;
}

/** A working status line. Pass announce={false} when the surrounding UI already announces it. */
export function MannaWorking({
  children,
  className = "manna-label",
  as: Element = "p",
  announce = true,
  lang,
}: {
  children: ReactNode;
  className?: string;
  as?: "p" | "span";
  announce?: boolean;
  lang?: string;
}) {
  return (
    <Element className={className} role={announce ? "status" : undefined} lang={lang}>
      <span className="star is-working" aria-hidden="true" />
      {children}
    </Element>
  );
}

/**
 * Something still loading. Without a label (a page or a section reading its data) it is the
 * content's shape, three gray lines, so the layout does not jump when the data comes (#576); the
 * word stays for screen readers. A label says what is going on, so it stays text.
 */
export function Loading({ label }: { label?: string }) {
  if (label === undefined) {
    return (
      <div className="loading-skeleton" aria-live="polite">
        <span className="sr-only">載入中…</span>
        <span className="skeleton-line is-title" aria-hidden="true" />
        <span className="skeleton-line" aria-hidden="true" />
        <span className="skeleton-line is-short" aria-hidden="true" />
      </div>
    );
  }
  return (
    <p className="loading-text" aria-live="polite">
      {label}
    </p>
  );
}

export function PrivacyHint() {
  return <p className="field-hint">請不要輸入學生姓名或其他個人資料。</p>;
}
