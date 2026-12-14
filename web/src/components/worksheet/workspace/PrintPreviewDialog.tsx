import { useCallback, useEffect, useId, useState } from "react";
import { api, errorMessage } from "../../../api/client";
import type { WsAudience, WsExportFormat, WsLevel, WsSheet } from "../../../api/types";
import { LEVEL_LABEL } from "../../../lib/worksheet";
import { Dialog } from "../../Dialog";
import { ErrorText } from "../../common";
import { SheetPreview } from "../../prep/SheetPreview";

import { SheetViewPicker } from "../SheetViewPicker";

/**
 * 列印樣式預覽: the sheet as the server assembles it (the same projection the exports use), read
 * only, for the version the teacher is on. The workspace has saved before it opens.
 *
 * With two versions or more, the teacher version can be an overlay (issue #289): this version
 * with every support it adds over another one (the base) marked by kind, a summary card on top,
 * a switch that hides the marked supports (what is left is the base's sheet) and its own
 * downloads.
 */
export function PrintPreviewDialog({
  worksheetId,
  levels,
  level: initialLevel,
  audience: initialAudience,
  studentOrder = [],
  returnFocus,
  onClose,
}: {
  worksheetId: number;
  levels: WsLevel[];
  level: WsLevel;
  audience: WsAudience;
  /** The worksheet's `student_order`, for the code each version tab shows. */
  studentOrder?: readonly WsLevel[];
  returnFocus: () => HTMLElement | null;
  onClose: () => void;
}) {
  const ids = useId();
  const [audience, setAudience] = useState<WsAudience>(initialAudience);
  const [level, setLevel] = useState<WsLevel>(initialLevel);
  const [base, setBase] = useState<WsLevel | "">("");
  const [showAdded, setShowAdded] = useState(true);
  const [sheet, setSheet] = useState<WsSheet | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [downloading, setDownloading] = useState<WsExportFormat | null>(null);

  // The base is another version of a teacher sheet; it goes when either stops being true.
  const bases = levels.filter((l) => l !== level);
  const overlayBase = audience === "teacher" && base !== "" && base !== level ? base : undefined;

  useEffect(() => {
    let alive = true;
    api
      .worksheetSheet(worksheetId, audience, level, overlayBase)
      .then((s) => {
        if (!alive) return;
        setSheet(s);
        setError(null);
      })
      .catch((err: unknown) => {
        if (alive) setError(errorMessage(err));
      });
    return () => {
      alive = false;
    };
  }, [worksheetId, audience, level, overlayBase]);

  // Stable: the preview reads the pictures through it.
  const loadImage = useCallback((imageId: number) => api.worksheetImage(worksheetId, imageId), [worksheetId]);

  const download = (format: WsExportFormat) => {
    if (!overlayBase) return;
    setDownloading(format);
    api
      .exportWorksheet(worksheetId, { format, level, audience: "teacher", base: overlayBase })
      .then(() => setError(null))
      .catch((err: unknown) => setError(errorMessage(err)))
      .finally(() => setDownloading(null));
  };

  return (
    <Dialog title="列印樣式預覽" size="large" returnFocus={returnFocus} onClose={onClose}>
      <div className="ws-print-preview" lang="zh-Hant">
        <p className="quiet-note">這是匯出、列印出來的樣子（只能看，要改請回學習單）。</p>
        <div className="ws-tool-row">
          <SheetViewPicker
            audience={{ current: audience, onChange: setAudience }}
            levels={levels}
            level={level}
            onLevel={setLevel}
            panelId={`${ids}-sheet`}
            studentOrder={studentOrder}
          />
        </div>
        {audience === "teacher" && bases.length > 0 && (
          <div className="ws-tool-row ws-overlay-tools">
            <label>
              疊加對照{" "}
              <select
                value={overlayBase ?? ""}
                onChange={(e) => {
                  setBase(e.target.value as WsLevel | "");
                  setShowAdded(true);
                }}
              >
                <option value="">不疊加</option>
                {bases.map((b) => (
                  <option key={b} value={b}>
                    標出比{LEVEL_LABEL[b]}多的鷹架
                  </option>
                ))}
              </select>
            </label>
            {overlayBase && (
              <>
                <label>
                  <input type="checkbox" checked={showAdded} onChange={(e) => setShowAdded(e.target.checked)} />{" "}
                  顯示{LEVEL_LABEL[level]}加上的鷹架
                </label>
                <button type="button" className="secondary-button small-button" disabled={downloading !== null} onClick={() => download("docx")}>
                  {downloading === "docx" ? "下載中…" : "下載疊加版 Word"}
                </button>
                <button type="button" className="secondary-button small-button" disabled={downloading !== null} onClick={() => download("pdf")}>
                  {downloading === "pdf" ? "下載中…" : "下載疊加版 PDF"}
                </button>
              </>
            )}
          </div>
        )}
        <div
          id={`${ids}-sheet`}
          role={levels.length > 1 ? "tabpanel" : undefined}
          aria-labelledby={levels.length > 1 ? `${ids}-sheet-tab-${level}` : undefined}
        >
          <ErrorText message={error} />
          {!sheet && !error && <p className="quiet-note">載入中…</p>}
          {sheet && (
            <SheetPreview
              sheet={sheet}
              pictures={{ worksheetId, load: loadImage }}
              showAdded={showAdded}
            />
          )}
        </div>
      </div>
    </Dialog>
  );
}
