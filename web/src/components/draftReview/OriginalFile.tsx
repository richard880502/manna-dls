import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { MaterialDetail } from "../../api/types";
import { ErrorText, Loading } from "../common";
import { MaterialContent } from "../material/MaterialViewer";

/** The server shows this many pages of a PDF at most (`materials::pages::MAX_PAGES`). */
export const MAX_PAGES = 60;

/** The nearest ancestor that scrolls (the dialog's body): "near" is measured there. Null: the page. */
function scroller(node: HTMLElement): HTMLElement | null {
  for (let at = node.parentElement; at; at = at.parentElement) {
    const { overflowY } = getComputedStyle(at);
    if (overflowY === "auto" || overflowY === "scroll") return at;
  }
  return null;
}

/**
 * The page as a picture, fetched only while it is near the part of the list on screen (a long PDF
 * is not all loaded at once). Each page is rendered on the server, a few at a time for everyone:
 * a request still waiting is stopped when its page moves far out of view again or the dialog
 * closes, so scrolling past twenty pages, or closing at once, does not leave them queued there.
 */
function PageImage({ materialId, page, total }: { materialId: number; page: number; total: number }) {
  const holder = useRef<HTMLElement>(null);
  const [near, setNear] = useState(typeof IntersectionObserver === "undefined");
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState("");

  // Watched until the picture is in: coming near starts the request, going far again stops it.
  useEffect(() => {
    const node = holder.current;
    if (url || !node || typeof IntersectionObserver === "undefined") return undefined;
    const watcher = new IntersectionObserver((entries) => {
      const last = entries[entries.length - 1];
      if (last) setNear(last.isIntersecting);
    }, { root: scroller(node), rootMargin: "600px 0px" });
    watcher.observe(node);
    return () => watcher.disconnect();
  }, [url]);

  useEffect(() => {
    if (!near || url || error) return undefined;
    const request = new AbortController();
    api.materialPage(materialId, page, request.signal).then((blob) => {
      if (!request.signal.aborted) setUrl(URL.createObjectURL(blob));
    }).catch((err: unknown) => {
      if (!request.signal.aborted) setError(errorMessage(err));
    });
    return () => request.abort();
  }, [materialId, page, near, url, error]);

  useEffect(() => () => {
    if (url) URL.revokeObjectURL(url);
  }, [url]);

  return (
    <figure className="original-page" ref={holder}>
      <figcaption className="meta">第 {page} 頁／共 {total} 頁</figcaption>
      {url ? <img src={url} alt={`原檔第 ${page} 頁`} /> : (
        <div className="original-page-blank">
          {error ? (
            <>
              <ErrorText message={error} />
              <button type="button" className="text-link is-plain" onClick={() => setError("")}>再試一次</button>
            </>
          ) : near && <Loading label={`載入第 ${page} 頁…`} />}
        </div>
      )}
    </figure>
  );
}

const isPdf = (material: MaterialDetail) =>
  material.has_file && (material.content_type === "application/pdf" || /\.pdf$/i.test(material.filename ?? ""));

/**
 * 「查看上傳原檔」: the file the teacher uploaded, read-only. A PDF shows its pages as they look
 * (the server renders them as pictures: the browser's own PDF viewer needs a response without the
 * sandbox every file is sent with, and phones do not show a PDF inside a page). A Word file keeps
 * the text view, with a line saying why: its layout cannot be drawn here.
 */
export function OriginalFile({ materialId }: { materialId: number }) {
  const [material, setMaterial] = useState<MaterialDetail | null>(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let live = true;
    api.getLibraryMaterial(materialId).then((value) => {
      if (live) setMaterial(value);
    }).catch((err: unknown) => {
      if (live) setError(errorMessage(err));
    });
    return () => { live = false; };
  }, [materialId, attempt]);

  if (!material) {
    return error ? (
      <>
        <ErrorText message={error} />
        <button type="button" className="text-link is-plain" onClick={() => { setError(""); setAttempt((n) => n + 1); }}>再試一次</button>
      </>
    ) : <Loading label="讀取原檔中…" />;
  }
  const pages = material.page_count;
  if (isPdf(material) && pages) {
    const shown = Math.min(pages, MAX_PAGES);
    return (
      <div className="original-file">
        <p className="field-hint">這是你上傳的 PDF 原本的樣子，只能看、不能改；要修改請在初稿的區塊裡改。</p>
        {pages > shown && <p className="field-hint">只顯示前 {shown} 頁（共 {pages} 頁）。</p>}
        <div className="original-pages">
          {Array.from({ length: shown }, (_, index) => (
            <PageImage key={`${materialId}:${index}`} materialId={materialId} page={index + 1} total={pages} />
          ))}
        </div>
      </div>
    );
  }
  return (
    <div className="original-file">
      <p className="field-hint">
        {isPdf(material)
          ? "這份 PDF 的頁面暫時顯示不出來，下面是 Manna 讀到的文字。"
          : "Word 檔的原本版面沒辦法在這裡顯示，下面是 Manna 讀到的文字。"}
      </p>
      <MaterialContent materialId={materialId} annotate={false} />
    </div>
  );
}
