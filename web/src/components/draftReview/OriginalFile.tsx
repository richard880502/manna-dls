import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { MaterialDetail } from "../../api/types";
import { ErrorText, Loading } from "../common";
import { MaterialContent } from "../material/MaterialViewer";

/** The server shows this many pages of a PDF at most (`materials::pages::MAX_PAGES`). */
export const MAX_PAGES = 60;

/** The page as a picture, fetched when it is about to be seen (a long PDF is not all loaded at once). */
function PageImage({ materialId, page, total }: { materialId: number; page: number; total: number }) {
  const holder = useRef<HTMLElement>(null);
  const [near, setNear] = useState(typeof IntersectionObserver === "undefined");
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    const node = holder.current;
    if (near || !node) return undefined;
    const watcher = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) setNear(true);
    }, { rootMargin: "600px 0px" });
    watcher.observe(node);
    return () => watcher.disconnect();
  }, [near]);

  useEffect(() => {
    if (!near) return undefined;
    let live = true;
    let made: string | null = null;
    api.materialPage(materialId, page).then((blob) => {
      if (!live) return;
      made = URL.createObjectURL(blob);
      setUrl(made);
    }).catch((err: unknown) => {
      if (live) setError(errorMessage(err));
    });
    return () => {
      live = false;
      if (made) URL.revokeObjectURL(made);
      setUrl(null);
    };
  }, [materialId, page, near, attempt]);

  return (
    <figure className="original-page" ref={holder}>
      <figcaption className="meta">第 {page} 頁／共 {total} 頁</figcaption>
      {url ? <img src={url} alt={`原檔第 ${page} 頁`} /> : (
        <div className="original-page-blank">
          {error ? (
            <>
              <ErrorText message={error} />
              <button type="button" className="text-link is-plain" onClick={() => { setError(""); setAttempt((n) => n + 1); }}>再試一次</button>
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
            <PageImage key={index} materialId={materialId} page={index + 1} total={pages} />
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
