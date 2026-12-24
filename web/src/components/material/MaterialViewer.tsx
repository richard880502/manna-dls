import { PANE_WIDTH_KEY,readStored,writeStored } from "../../lib/storage";
import { useMediaQuery } from "../../lib/useMediaQuery";
import { Icon } from "../Icon";
import { useCallback,useEffect,useRef,useState,type KeyboardEvent,type ReactNode } from "react";
import type { MaterialDetail,SopMaterial } from "../../api/types";
import {
  KIND_LABEL
} from "../../lib/materials";
import { MaterialContent } from "./MaterialContent";

export { MaterialContent, type MaterialContentProps } from "./MaterialContent";

// ---------------------------------------------------------------- the viewer

const PANE_MIN = 320;
const PANE_MAX = 760;
const PANE_DEFAULT = 448;

function loadPaneWidth(): number {
  const stored = Number(readStored(PANE_WIDTH_KEY));
  return Number.isFinite(stored) && stored >= PANE_MIN && stored <= PANE_MAX ? stored : PANE_DEFAULT;
}

export interface MaterialViewerProps {
  /** The material to show; null shows `empty`. */
  materialId: number | null;
  /**
   * `panel`: slides in from the left over the page's side rail (the lesson SOP's 對照教材).
   * `pane`: an in-flow column beside the work area that can be resized, collapsed and taken
   * full screen (the worksheet generator). At phone width both are a full-screen sheet.
   */
  mode: "panel" | "pane";
  /** Panel mode: whether it is showing. A pane decides for itself (collapse). */
  open?: boolean;
  /** Panel mode: its heading and close button, when it is not the lesson's own material. */
  heading?: string;
  closeLabel?: string;
  /** Panel mode: 收起教材 and Escape. */
  onClose?: () => void;
  /** The material when the page already has it (skips one request). */
  material?: MaterialDetail | SopMaterial | null;
  /** What to say when there is no material. */
  empty?: ReactNode;
  /** Notes on the text (the teacher's own materials). A platform material is read only. */
  annotate?: boolean;
  /** Only these paragraphs of the material (see MaterialContent). */
  only?: readonly string[] | null;
}

/**
 * 教材檢視: the material, readable while working on something else, with the teacher's notes.
 * One component for the lesson SOP and the worksheet generator (docs/DESIGN_OVERHAUL.md).
 *
 * ```tsx
 * <div className="ws-split">
 *   <div className="ws-pane-material"><MaterialViewer mode="pane" materialId={materialId} /></div>
 *   <div className="ws-main">…settings, result or editor…</div>
 * </div>
 * ```
 */
export function MaterialViewer({
  materialId,
  mode,
  open = true,
  onClose,
  material,
  empty,
  annotate = true,
  only,
  heading = "教材",
  closeLabel = "收起教材",
}: MaterialViewerProps) {
  const closeRef = useRef<HTMLButtonElement>(null);
  // The material pane starts closed where it would cover the worksheet on arrival.
  const overlayWidth = useMediaQuery("(max-width: 75rem)");
  const [collapsed, setCollapsed] = useState(() => mode === "pane" && overlayWidth);
  const [full, setFull] = useState(false);
  const [width, setWidth] = useState(loadPaneWidth);
  const showing = mode === "panel" ? open : !collapsed;

  useEffect(() => {
    if (mode !== "panel" || !open) return;
    closeRef.current?.focus();
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") onClose?.();
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [mode, open, onClose]);

  const resize = useCallback((next: number) => {
    const clamped = Math.min(PANE_MAX, Math.max(PANE_MIN, Math.round(next)));
    setWidth(clamped);
    writeStored(PANE_WIDTH_KEY, String(clamped));
  }, []);

  const startDrag = (event: React.PointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    const startX = event.clientX;
    const startWidth = width;
    const onMove = (e: PointerEvent) => resize(startWidth + (e.clientX - startX));
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  const onSeparatorKey = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "ArrowLeft") resize(width - 24);
    else if (event.key === "ArrowRight") resize(width + 24);
    else if (event.key === "Home") resize(PANE_MIN);
    else if (event.key === "End") resize(PANE_MAX);
    else return;
    event.preventDefault();
  };

  const body =
    materialId === null ? (
      (empty ?? <p className="quiet-note">還沒有教材。</p>)
    ) : (
      <MaterialContent key={materialId} materialId={materialId} material={material} annotate={annotate} only={only} />
    );

  if (mode === "panel") {
    if (!open) return null;
    return (
      <aside id="material-viewer" className="material-viewer" aria-label={heading}>
        <div className="material-viewer-head">
          <h2>{heading}</h2>
          <button type="button" className="text-link is-plain" ref={closeRef} onClick={onClose}>
            {closeLabel}
          </button>
        </div>
        {body}
      </aside>
    );
  }

  if (!showing) {
    return (
      <aside className="material-pane is-collapsed" aria-label="教材">
        <button type="button" className="material-pane-open" aria-expanded={false} onClick={() => setCollapsed(false)}>
          <Icon name="library" />
          <span className="rail-label">對照教材</span>
        </button>
      </aside>
    );
  }
  return (
    <aside
      className={`material-pane${full ? " is-full" : ""}`}
      aria-label="教材"
      style={full ? undefined : { width: `${width}px` }}
    >
      <div className="material-viewer-head">
        <h2>教材{material?.kind && material.kind !== "text" ? `：${KIND_LABEL[material.kind]}` : ""}</h2>
        <div className="material-pane-tools">
          <button type="button" className="text-link is-plain" aria-pressed={full} onClick={() => setFull(!full)}>
            {full ? "離開全螢幕" : "全螢幕"}
          </button>
          <button
            type="button"
            className="text-link is-plain"
            aria-expanded
            onClick={() => {
              setFull(false);
              setCollapsed(true);
            }}
          >
            收起教材
          </button>
        </div>
      </div>
      <div className="material-pane-body">{body}</div>
      {!full && (
        <div
          className="material-pane-resizer"
          role="separator"
          aria-orientation="vertical"
          aria-label="調整教材欄的寬度"
          aria-valuemin={PANE_MIN}
          aria-valuemax={PANE_MAX}
          aria-valuenow={width}
          tabIndex={0}
          onPointerDown={startDrag}
          onKeyDown={onSeparatorKey}
        />
      )}
    </aside>
  );
}
