import { Fragment, useEffect, useId, useRef, useState } from "react";
import { MaterialTextDialog, ParagraphPickerDialog } from "../components/material/LongMaterial";
import { Link, useLocation, useNavigate, useParams } from "react-router";
import { api, errorMessage } from "../api/client";
import { ErrorText, Loading } from "../components/common";
import { DraftCheckSide, sheetBlockNames } from "../components/draftReview/DraftCheckSide";
import { SideTabs, sidePanelProps, type SideView } from "../components/draftReview/SideTabs";
import { MemorySuggestions } from "../components/memory/MemorySuggestions";
import { ResourcesPanel } from "../components/worksheet/ResourcesPanel";
import { WorksheetMaterialPane, type MaterialPaneSlot } from "../components/worksheet/MaterialPane";
import { OptionsView } from "../components/worksheet/OptionsView";
import { SaveStatus } from "../components/worksheet/workspace/SaveStatus";
import { WorksheetWorkspace } from "../components/worksheet/workspace/WorksheetWorkspace";
import { useFlushOnUnmount, useWorksheet } from "../components/worksheet/useWorksheet";
import { useBlockSpot } from "../lib/useBlockSpot";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useWorksheetActivity } from "../lib/useWorksheetActivity";
import { OwnerName } from "../components/community/OwnerName";

const defaultMaterialPane: MaterialPaneSlot = (props) => <WorksheetMaterialPane {...props} />;

interface WorksheetPageProps {
  /**
   * The material column. This is the seam for the materials branch: its `MaterialViewer` (with
   * annotations) is passed here and nothing else on the page changes. Default: the read-only
   * print view of [`WorksheetMaterialPane`].
   */
  materialPane?: MaterialPaneSlot;
}

export function WorksheetPage({ materialPane = defaultMaterialPane }: WorksheetPageProps) {
  const { worksheetId } = useParams();
  const id = Number(worksheetId);
  if (!Number.isInteger(id) || id <= 0) return <ErrorText message="找不到這份學習單。" />;
  return <WorksheetPageBody key={id} id={id} materialPane={materialPane} />;
}

function WorksheetPageBody({ id, materialPane }: { id: number; materialPane: MaterialPaneSlot }) {
  const ws = useWorksheet(id);
  const state = ws.state;
  useDocumentTitle(state ? state.title || "未命名的學習單" : "學習單");
  useWorksheetActivity(state !== null && ws.status === "ready");
  /** null: follow the worksheet (options until it was generated, then the result). */
  const [view, setView] = useState<"options" | "result" | null>(null);
  /** 修改課文 / 只選要用的段落, opened from the material column or from a message about the material. */
  const [fix, setFix] = useState<"edit" | "pick" | null>(null);
  /**
   * A worksheet made from 初稿檢核 shows that check beside it (left column: 課文｜SIOP 檢核). It
   * opens on the check: that is what the teacher came to work through. Once opened it stays
   * mounted, so its place and what she typed stay when she looks at the text and comes back.
   */
  const sideIds = useId();
  const [side, setSide] = useState<SideView>("check");
  const [checkOpened, setCheckOpened] = useState(true);
  const { lit, show } = useBlockSpot();
  const location = useLocation();
  const blockToShow = useRef((location.state as { draftBlock?: string } | null)?.draftBlock);
  useEffect(() => {
    const block = blockToShow.current;
    if (!block || !state?.draft_review || !state.generated) return;
    blockToShow.current = undefined;
    if (state.content.blocks.some((entry) => entry.id === block && entry.enabled)) show(block);
  }, [state, show]);

  // Whatever is still pending is saved when the page is left.
  useFlushOnUnmount(ws.flush);

  if (ws.status === "loading") return <Loading />;
  if (ws.status === "error" || !state) {
    return (
      <>
        <ErrorText message={ws.loadError ?? "找不到這份學習單。"} />
        <p className="after-rows">
          <button type="button" className="text-link is-plain" onClick={ws.reload}>
            再試一次
          </button>
          　<Link to="/prep">回我的作品</Link>
        </p>
      </>
    );
  }

  const shown = view ?? (state.generated ? "result" : "options");
  /** The library entry the material came from: its text can be edited and paragraphs chosen. */
  const libraryId = state.material.source.material_id ?? null;
  const draftReview = state.draft_review;
  const material = materialPane({
    material: state.material,
    onReplace: ws.saveMaterial,
    locked: state.running || ws.busy,
    ...(libraryId ? { onEditText: () => setFix("edit"), onPickParagraphs: () => setFix("pick") } : {}),
  });

  return (
    <>
      <div className="head-row page-head ws-page-head">
        <div>
          {state.prep_session_id ? (
            <p className="crumbs prep-back">
              <Link to={`/prep/${state.prep_session_id}`}>回到備課對話</Link>
            </p>
          ) : state.generated ? (
            <OpenChat worksheetId={id} flush={ws.flush} />
          ) : null}
          <p className="crumbs">
            <Link to="/prep">我的作品</Link>
            {draftReview && <> / <Link to={`/draft-reviews/${draftReview.review_id}`}>回 SIOP 檢核</Link></>}
            {state.lesson && (
              <>
                {" "}
                / <Link to={`/units/${state.lesson.unit_id}`}>{state.lesson.unit_title}</Link> /{" "}
                <Link to={`/lessons/${state.lesson.id}`}>{state.lesson.title}</Link>
              </>
            )}
          </p>
          <h1>{shown === "options" ? "做一份學習單" : state.title || "未命名的學習單"}</h1>
          {draftReview && <p className="quiet-note">已用初稿第 {draftReview.version_no} 版轉成學習單。</p>}
          {state.remixed_from && (
            <p className="quiet-note ws-remix-line">
              改編自「{state.remixed_from.title.trim() || "未命名的學習單"}」（
              <OwnerName name={state.remixed_from.owner_name} ownerKey={state.remixed_from.owner_key} />）
            </p>
          )}
          {state.composed_from.length > 0 && (
            <p className="quiet-note ws-remix-line">
              改編自
              {state.composed_from.map((from, i) => (
                <Fragment key={from.id}>
                  {i > 0 && "、"}「{from.title.trim() || "未命名的學習單"}」（
                  <OwnerName name={from.owner_name} ownerKey={from.owner_key} />）
                </Fragment>
              ))}
            </p>
          )}
          {state.template && (
            <p className="quiet-note ws-template-line">
              依版型：<Link to={`/templates/${state.template.id}`}>{state.template.title.trim() || "未命名的版型"}</Link>{" "}
              第 {state.template.version_no} 版
            </p>
          )}
        </div>
        {/* The workspace shows it in its toolbar; the options have none. */}
        {shown === "options" && <SaveStatus ws={ws} />}
      </div>

      <MemorySuggestions floating filter={{ worksheetId: id }} watch={`${state.versions_count}:${state.running}`} />

      <div className="ws-split">
        <div className="ws-pane-material">
          {draftReview ? (
            <>
              <SideTabs ids={sideIds} mainLabel="課文" view={side} checkMounted={checkOpened}
                onChange={(next) => { setSide(next); if (next === "check") setCheckOpened(true); }} />
              <div className="ws-material-slot" hidden={side !== "main"} {...sidePanelProps(sideIds, "main")}>
                {material}
              </div>
              {checkOpened && (
                <div className="ws-check-slot" hidden={side !== "check"} {...sidePanelProps(sideIds, "check")}>
                  <DraftCheckSide
                    source={draftReview}
                    blocks={sheetBlockNames(state.content)}
                    onShowBlock={(blockId) => {
                      const hidden = shown === "options";
                      if (hidden) setView("result");
                      show(blockId, hidden ? 120 : 0);
                    }}
                  />
                </div>
              )}
            </>
          ) : material}
          <ResourcesPanel worksheetId={id} blocks={sheetBlockNames(state.content)} />
        </div>
        <div className="ws-main">
          {shown === "options" ? (
            <OptionsView
              ws={ws}
              onGenerated={() => setView(null)}
              onBack={state.generated ? () => setView("result") : undefined}
              {...(libraryId ? { onEditText: () => setFix("edit"), onPickParagraphs: () => setFix("pick") } : {})}
            />
          ) : (
            <WorksheetWorkspace ws={ws} onAdjust={() => setView("options")} highlight={lit} />
          )}
        </div>
      </div>

      {fix === "edit" && libraryId && (
        <MaterialTextDialog
          materialId={libraryId}
          from="worksheet"
          onClose={() => setFix(null)}
          onSaved={async (detail) => {
            // The worksheet keeps its own copy: take the edited text again, keeping the chosen
            // paragraphs that are still there.
            const chosen = state.material.source.selected_ids ?? [];
            const still = chosen.filter((pid) => detail.paragraphs.some((p) => p.id === pid));
            await ws.saveSelection(still.length > 0 ? still : null);
          }}
        />
      )}
      {fix === "pick" && libraryId && (
        <ParagraphPickerDialog
          materialId={libraryId}
          initial={state.material.source.selected_ids ?? null}
          onClose={() => setFix(null)}
          onSave={async (ids) => {
            const ok = await ws.saveSelection(ids);
            if (!ok) throw new Error("沒有儲存成功，請再試一次。");
          }}
        />
      )}
    </>
  );
}

/**
 * 用對話修改: a worksheet made outside a conversation (逐步設計, 初稿檢核, …) gets one, made the first
 * time this is pressed (the server answers with the same one after that), and the page goes there.
 * What is pending is saved first, so the conversation starts from the version on screen.
 */
function OpenChat({ worksheetId, flush }: { worksheetId: number; flush: () => Promise<string | null> }) {
  const navigate = useNavigate();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function open() {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const unsaved = await flush();
      if (unsaved) {
        setError(`學習單的修改還沒存好，所以先不打開對話：${unsaved}`);
        return;
      }
      const opened = await api.openWorksheetPrepSession(worksheetId);
      navigate(`/prep/${opened.session_id}`);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="crumbs prep-back ws-open-chat">
      <button type="button" className="text-link" aria-disabled={busy || undefined} onClick={() => void open()}>
        用對話修改
      </button>
      <span className="quiet-note"> 在旁邊的對話請 Manna 改這份學習單</span>
      <ErrorText message={error} />
    </div>
  );
}
