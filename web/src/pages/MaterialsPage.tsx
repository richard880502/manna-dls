import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useSearchParams } from "react-router";
import { Navigate, useLocation } from "react-router";
import { api } from "../api/client";
import type { MaterialCard as MaterialCardData, MaterialDetail } from "../api/types";
import { LoadError, Loading } from "../components/common";
import { MaterialBrowser } from "../components/library/BrowsePanel";
import { MoreMenu, UseMaterialMenu } from "../components/library/Cards";
import {
  LINK_NEEDS_TEXT,
  PASTE_TO_USE,
  PREVIEW,
  cardTitle,
  needsPastedText,
  unusableReason,
  usableMaterial,
} from "../components/library/labels";
import { Dialog } from "../components/Dialog";
import { DeleteMaterialDialog } from "../components/material/DeleteMaterialDialog";
import { MaterialTextDialog } from "../components/material/LongMaterial";
import {
  ADD_WAY_LABEL,
  MaterialAddForm,
  titleOf,
  useMaterialLibrary,
  type AddWay,
} from "../components/material/MaterialLibrary";
import { MaterialViewer } from "../components/material/MaterialViewer";
import { OcrFollow } from "../components/material/Ocr";
import { OncePerPage } from "../components/OncePerPage";
import { RenameDialog } from "../components/RenameDialog";
import { useApp } from "../context/AppContext";
import { MATERIAL_TITLE_MAX, formatBytes } from "../lib/materials";
import { ocrOpen } from "../lib/ocr";
import { can } from "../lib/permissions";
import { useDocumentTitle } from "../lib/useDocumentTitle";

function materialIdOf(param: string | null): number | null {
  const id = Number(param);
  return Number.isInteger(id) && id > 0 ? id : null;
}

/**
 * 我的教材 (/materials): the teacher's own materials as cards, with 上傳檔案, 貼上文字 and 加入網址
 * at the top. A card previews in the viewer (with the teacher's notes), opens a tool with it,
 * and behind ⋯ is renamed or deleted for good (after a confirmation that says what goes with it).
 * A link kept without its text offers 貼上內文後出題 instead (#583): its text is pasted into the
 * same material, and then its 用這篇出題 menu opens.
 */
function MyMaterials() {
  const ids = useId();
  const { library, error, reload, loading } = useMaterialLibrary();
  const [adding, setAdding] = useState<AddWay | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [changed, setChanged] = useState(0);
  // `?open=<id>` (a ⌘K search result) opens that material's viewer, also when already on the page.
  const [searchParams, setSearchParams] = useSearchParams();
  const openParam = searchParams.get("open");
  const [seenOpen, setSeenOpen] = useState(openParam);
  const [viewing, setViewing] = useState<number | null>(() => materialIdOf(openParam));
  if (seenOpen !== openParam) {
    setSeenOpen(openParam);
    if (materialIdOf(openParam) !== null) setViewing(materialIdOf(openParam));
  }
  // The param is spent once read: only `open` is removed, so the same material can be opened
  // again from a search result.
  useEffect(() => {
    if (openParam === null) return;
    const next = new URLSearchParams(searchParams);
    next.delete("open");
    setSearchParams(next, { replace: true });
  }, [openParam, searchParams, setSearchParams]);
  const [renaming, setRenaming] = useState<MaterialCardData | null>(null);
  const [deleting, setDeleting] = useState<MaterialCardData | null>(null);
  /** The link whose text is being pasted (貼上內文後出題). */
  const [pasting, setPasting] = useState<MaterialCardData | null>(null);
  /** The material that just got its text: its 用這篇出題 menu opens once the list has it. */
  const [justFilled, setJustFilled] = useState<number | null>(null);
  /** A scanned upload Manna is still reading (OCR): its progress shows under the notice. */
  const [reading, setReading] = useState<MaterialDetail | null>(null);
  const closeViewer = useCallback(() => setViewing(null), []);
  /** The button (⋯ or 上傳檔案…) a dialog was opened from: focus goes back there. */
  const opener = useRef<HTMLElement | null>(null);
  const backToOpener = useCallback(() => opener.current, []);

  const refreshMaterials = () => {
    setChanged((n) => n + 1);
    reload();
  };

  const listChanged = (message: string) => {
    setNotice(message);
    refreshMaterials();
  };

  return (
    <section className="library-page" aria-labelledby={`${ids}-heading`}>
      <div className="head-row page-head">
        <div>
          <h1 id={`${ids}-heading`}>我的教材</h1>
          <p className="lead">你的課文、講義、圖片與影音。只有你看得到；一份教材可以用在好幾個課例和學習單。</p>
        </div>
        {library && (
          <p className="materials-usage">
            {library.usage.count} 份，檔案已使用 {formatBytes(library.usage.used_bytes)}／
            {formatBytes(library.usage.quota_bytes)}
          </p>
        )}
      </div>

      {error && <LoadError message={`無法讀取教材庫設定。${error}`} retry={refreshMaterials} />}
      {loading && !library && <Loading label="正在讀取教材庫設定…" />}
      <div className="button-row materials-add-row" role="group" aria-label="新增教材">
        {(["upload", "paste", "link"] as const).map((way) => (
          <button
            key={way}
            type="button"
            className="secondary-button"
            aria-haspopup="dialog"
            disabled={!library}
            onClick={(event) => {
              opener.current = event.currentTarget;
              setNotice(null);
              setAdding(way);
            }}
          >
            {ADD_WAY_LABEL[way]}
          </button>
        ))}
      </div>
      {adding && library && (
        <Dialog title={ADD_WAY_LABEL[adding]} returnFocus={backToOpener} onClose={() => setAdding(null)}>
          <MaterialAddForm
            key={adding}
            way={adding}
            library={library}
            onCancel={() => setAdding(null)}
            onAdded={(m) => {
              setAdding(null);
              setReading(ocrOpen(m.ocr) ? m : null);
              listChanged(`已加入「${titleOf(m)}」。`);
            }}
          />
        </Dialog>
      )}
      {notice && (
        <p className="quiet-note" role="status">
          {notice}
        </p>
      )}
      {reading && (
        <OcrFollow
          key={reading.id}
          material={reading}
          onDone={(m) => {
            setReading(null);
            listChanged(`「${titleOf(m)}」的文字辨識好了。${m.ocr?.error ? m.ocr.error : ""}`);
          }}
        />
      )}

      <MaterialBrowser
        area="mine"
        hasLibraryError={!!error}
        refreshSignal={changed}
        empty={<p className="empty-line">還沒有教材。{library && "上傳檔案、貼上文字或加入網址，就能在出題和學習單裡取用。"}</p>}
        renderActions={(card) => {
          const title = cardTitle(card);
          return (
            <>
              <button
                type="button"
                className="ghost-button small-button"
                aria-label={`${PREVIEW}「${title}」`}
                aria-expanded={viewing === card.id}
                aria-controls="material-viewer"
                onClick={() => setViewing((cur) => (cur === card.id ? null : card.id))}
              >
                {PREVIEW}
              </button>
              {needsPastedText(card) ? (
                <button
                  type="button"
                  className="primary-button small-button"
                  aria-haspopup="dialog"
                  aria-label={`${PASTE_TO_USE}「${title}」`}
                  aria-describedby={`${ids}-needs-text-${card.id}`}
                  onClick={(event) => {
                    opener.current = event.currentTarget;
                    setNotice(null);
                    setPasting(card);
                  }}
                >
                  {PASTE_TO_USE}
                </button>
              ) : (
                <UseMaterialMenu
                  card={card}
                  disabled={!usableMaterial(card)}
                  title={unusableReason(card)}
                  startOpen={justFilled === card.id}
                  onOpened={() => setJustFilled(null)}
                />
              )}
              <MoreMenu
                label={`更多動作「${title}」`}
                items={[
                  {
                    label: "改名",
                    onSelect: (from) => {
                      opener.current = from;
                      setRenaming(card);
                    },
                  },
                  {
                    label: "刪除",
                    onSelect: (from) => {
                      opener.current = from;
                      setDeleting(card);
                    },
                  },
                ]}
              />
              {/* Last, so it takes the line under the buttons rather than splitting them. */}
              {needsPastedText(card) && (
                <p className="lib-card-note" id={`${ids}-needs-text-${card.id}`}>
                  {LINK_NEEDS_TEXT}
                </p>
              )}
            </>
          );
        }}
      />

      <MaterialViewer mode="panel" materialId={viewing} open={viewing !== null} onClose={closeViewer} />

      {renaming && (
        <RenameDialog
          title="教材改名"
          label="教材標題"
          initial={renaming.title}
          emptyMessage="請輸入教材標題。"
          maxLength={MATERIAL_TITLE_MAX}
          formClassName="material-rename"
          saveLabel="儲存標題"
          saveButtonClassName="primary-button small-button"
          returnFocus={backToOpener}
          onClose={() => setRenaming(null)}
          onSave={async (title) => {
            const saved = await api.updateLibraryMaterial(renaming.id, { title });
            setRenaming(null);
            listChanged(`已改名為「${titleOf(saved)}」。`);
          }}
        />
      )}
      {pasting && (
        <MaterialTextDialog
          materialId={pasting.id}
          from="library"
          heading={PASTE_TO_USE}
          saveLabel="儲存內文"
          returnFocus={backToOpener}
          onClose={() => setPasting(null)}
          onSaved={(saved) => {
            // The card has text once the list is read again; then its 用這篇出題 opens.
            setJustFilled(saved.id);
            listChanged(`已存好「${titleOf(saved)}」的內文，選一個出題方式。`);
          }}
        />
      )}
      {deleting && (
        <DeleteMaterialDialog
          card={deleting}
          returnFocus={backToOpener}
          onClose={() => setDeleting(null)}
          onDone={() => {
            if (viewing === deleting.id) setViewing(null);
            setDeleting(null);
            listChanged(`已永久刪除「${titleOf(deleting)}」。`);
          }}
        />
      )}
    </section>
  );
}

/** 我的教材. The old 我的版型 anchor (/materials#templates) now lives at 學習單範本's 我的範本. */
export function MaterialsPage() {
  useDocumentTitle("我的教材");
  const { teacher } = useApp();
  const { hash } = useLocation();
  if (hash === "#templates") return <Navigate to="/templates?tab=mine" replace />;
  if (!can(teacher, "use_materials")) {
    return (
      <div className="page-head">
        <h1>我的教材</h1>
        <p className="lead">你的帳號目前沒有使用教材庫的權限。</p>
      </div>
    );
  }
  return (
    <OncePerPage>
      <MyMaterials />
    </OncePerPage>
  );
}
