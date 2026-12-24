import { useCallback, useRef, useState } from "react";
import { useNavigate } from "react-router";
import { adminLibraryApi } from "../api/client";
import type { MaterialCard as MaterialCardData } from "../api/types";
import { MaterialBrowser } from "../components/library/BrowsePanel";
import { MoreMenu } from "../components/library/Cards";
import { ExamSectionDialog } from "../components/library/ExamSections";
import { pickedOf } from "../components/library/LibraryPicker";
import { PREVIEW, unusableReason, usableMaterial } from "../components/library/labels";
import { PLATFORM_MATERIAL_DELETE_NOTE, PlatformDeleteDialog } from "../components/library/PlatformDeleteDialog";
import { MaterialViewer } from "../components/material/MaterialViewer";
import { useApp } from "../context/AppContext";
import { SECTION_PICK, type ExamRange } from "../lib/examSections";
import { emptyHomeDraft, type HomeRestore } from "../lib/longMaterial";
import { can } from "../lib/permissions";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { materialTitle } from "../lib/materials";

/**
 * 平台教材 (/reference): the knowledge base's exam papers (past 學測／統測, #676); its other files are
 * reached from a paper, as 參考資料. A paper is read only; each card opens in the viewer (where the
 * teacher's own notes, which only she sees, work as on her own materials), and 選大題 takes one 大題
 * (or the whole paper) to the home page's chat window, where she picks what to make.
 * Accounts that manage the knowledge base (`manage_knowledge`) also delete one from its card's ⋯,
 * as in 教材與範本管理; other teachers see no ⋯.
 */
export function ReferencePage() {
  useDocumentTitle("平台教材");
  const { teacher } = useApp();
  const manages = can(teacher, "manage_knowledge");
  const [viewing, setViewing] = useState<number | null>(null);
  const [deleting, setDeleting] = useState<MaterialCardData | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [changed, setChanged] = useState(0);
  const closeViewer = useCallback(() => setViewing(null), []);
  /** The card's ⋯: focus goes back there, or to the heading once the card is gone. */
  const opener = useRef<HTMLElement | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const navigate = useNavigate();
  /** The paper whose 大題 is being asked. */
  const [picking, setPicking] = useState<MaterialCardData | null>(null);

  function use(card: MaterialCardData, range: ExamRange) {
    const restore = {
      ...emptyHomeDraft(),
      choice: { way: "library" as const, picked: pickedOf(card), title: "", text: "" },
      selection: range?.ids ?? null,
      selectionLabel: range?.label ?? null,
      // Which part to use was just answered.
      longOk: card.id,
    };
    navigate("/", { state: { restore } satisfies HomeRestore });
  }
  const backToOpener = useCallback(
    () => (opener.current?.isConnected ? opener.current : heading.current),
    [],
  );
  return (
    <section className="library-page" aria-labelledby="reference-heading">
      <div className="page-head">
        <h1 id="reference-heading" ref={heading} tabIndex={-1}>
          平台教材
        </h1>
        <p className="lead">歷屆學測、統測英文試題。選一個大題，就能拿來備課。</p>
      </div>
      {notice && (
        <p className="quiet-note" role="status">
          {notice}
        </p>
      )}
      <MaterialBrowser
        area="papers"
        refreshSignal={changed}
        empty={<p className="empty-line">還沒有試題。</p>}
        renderActions={(card) => {
          const title = materialTitle(card);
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
              <button
                type="button"
                className="primary-button small-button"
                aria-label={`${SECTION_PICK}「${title}」`}
                aria-haspopup="dialog"
                title={unusableReason(card)}
                disabled={!usableMaterial(card)}
                onClick={() => setPicking(card)}
              >
                {SECTION_PICK}
              </button>
              {manages && (
                <MoreMenu
                  label={`更多動作「${title}」`}
                  opener={opener}
                  items={[{ label: "刪除", onSelect: () => setDeleting(card) }]}
                />
              )}
            </>
          );
        }}
      />
      <MaterialViewer
        mode="panel"
        materialId={viewing}
        open={viewing !== null}
        onClose={closeViewer}
      />
      {picking && (
        <ExamSectionDialog
          materialId={picking.id}
          title={materialTitle(picking)}
          onClose={() => setPicking(null)}
          onChoose={(range) => use(picking, range)}
        />
      )}
      {deleting && (
        <PlatformDeleteDialog
          title={materialTitle(deleting)}
          note={PLATFORM_MATERIAL_DELETE_NOTE}
          remove={() => adminLibraryApi.deleteMaterial(deleting.id)}
          returnFocus={backToOpener}
          onClose={() => setDeleting(null)}
          onDone={() => {
            if (viewing === deleting.id) setViewing(null);
            setDeleting(null);
            setNotice(`已永久刪除「${materialTitle(deleting)}」。`);
            setChanged((n) => n + 1);
          }}
        />
      )}
    </section>
  );
}
