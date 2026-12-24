import { Tabs } from "../components/Tabs";
import { useMediaQuery } from "../lib/useMediaQuery";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { Icon } from "../components/Icon";
import { Link, useLocation, useNavigate, useParams } from "react-router";
import { api } from "../api/client";
import type { PrepTurn } from "../api/types";
import { ErrorText, LoadError, Loading } from "../components/common";
import { RunProgressPanel, useRunPanel } from "../components/RunProgress";
import { MaterialViewer } from "../components/material/MaterialViewer";
import { ExamReferences } from "../components/material/ExamReferences";
import {
  LongMaterialNotice,
  MaterialTextDialog,
  ParagraphPickerDialog,
} from "../components/material/LongMaterial";
import {
  BACK_STEP,
  CHANGE_MATERIAL,
  draftFromSession,
  isLongMaterial,
  loadOrigin,
  sameArticleDraft,
  type HomeRestore,
} from "../lib/longMaterial";
import { SAME_ARTICLE, SHEET_KINDS, isHomeTool, startLink, startToolOf } from "../lib/start";
import type { SheetKind } from "../lib/create";
import { useActiveClasses } from "../components/prep/ContextChips";
import { FOLDED_COLUMNS, TEXT_FOLDED_COLUMNS, useSplitResize } from "../components/prep/useSplitResize";
import { CHAT_COLLAPSED_KEY } from "../lib/storage";
import { useStoredFlag } from "../lib/useStoredFlag";
import { scrollToEl } from "../lib/scroll";
import { PrepImageThumbs } from "../components/prep/ImageAttach";
import type { SheetFlush, SheetInfo } from "../components/prep/PrepSheetPane";
import { MemorySuggestionCards, useMemorySuggestions } from "../components/memory/MemorySuggestions";
import { useReadyTemplates } from "../components/template/TemplateSelect";
import { ACTIVITY_FROM_WORKSHEET, AI_DISCLAIMER, KIND_LABEL, SOURCE_TURN_ID, hasWorksheet, isWorksheetKind, sessionTitle, sheetToShow, sourceTurn, type SheetToShow } from "../lib/prep";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useWorksheetWait } from "../lib/notifications";
import { registerSheetOpener } from "../lib/worksheetNotices";
import { useWorksheetActivity } from "../lib/useWorksheetActivity";
import { PrepComposer, type PrepTarget } from "../components/prep/PrepComposer";
import { PrepSessionHead } from "../components/prep/PrepSessionHead";
import { PrepSessionSheet } from "../components/prep/PrepSessionSheet";
import { SourceIntro } from "../components/prep/SourceIntro";
import { TurnResult } from "../components/prep/TurnResult";
import { reviseTargets, usePrepSession } from "../lib/usePrepSession";
import { useTabScrollMemory } from "../lib/useTabScrollMemory";

/** Below this width the conversation and the worksheet are two tabs of one column (prep.css matches). */
const NARROW_QUERY = "(max-width: 68.6875rem)";

/** The worksheet's block, scrolled into view (the editor's blocks carry `sheet-block-<id>`). */
function scrollToBlock(blockId: string) {
  scrollToEl(document.getElementById(`sheet-block-${blockId}`), "center");
}

/** Why the bar waits while the worksheet beside it is made from the settings form, or is not made yet (#345). */
const SHEET_MAKING = "Manna 正在產生左邊的學習單，做好後就能送出。";
const SHEET_UNMADE = "左邊的學習單產生之後，就能請 Manna 修改。";

/** The two panes below the split width, in tab order. */
const SPLIT_TABS = [
  ["chat", "對話"],
  ["sheet", "學習單"],
] as const;

export function PrepSessionPage() {
  const { sessionId } = useParams();
  const location = useLocation();
  const sheet = sheetToShow(location.state);
  const id = Number(sessionId);
  if (!Number.isInteger(id) || id <= 0) return <ErrorText message="找不到這次備課對話。" />;
  return <PrepSessionView key={sheet ? `${id}-${location.key}` : id} id={id} openedSheet={sheet} />;
}

function PrepSessionView({ id, openedSheet }: { id: number; openedSheet: SheetToShow | null }) {
  const ids = useId();
  const navigate = useNavigate();
  const classes = useActiveClasses();
  const templates = useReadyTemplates();
  // The worksheet pane registers how to save its pending edits, so a message is sent from the
  // saved version.
  const editFlush = useRef<SheetFlush | null>(null);
  const {
    session, apply, loadError, retryLoad, sending, setSending, sendError, setSendError, pollError,
    lastTurn, following, refreshSession, flash, pickedTurn, setPickedTurn, send,
    undoTurn, undone, afterVersionRestore,
  } = usePrepSession(id, editFlush, openedSheet?.worksheetId);
  useDocumentTitle(session ? sessionTitle(session) : "備課對話");
  useWorksheetActivity(
    (!!session?.source_worksheet || session?.turns.some((turn) => isWorksheetKind(turn.kind))) ?? false,
  );
  // Habit suggestions found in what the teacher typed (Manna asks; she decides): those of this
  // conversation's messages, and of 「改這一區」 on its worksheets (they carry the worksheet only,
  // so the teacher's pending ones are read and kept to this conversation below).
  const memory = useMemorySuggestions(
    {},
    session ? session.turns.map((t) => `${t.id}:${t.status}`).join(",") : "",
  );
  // The turn whose worksheet card first had its sheet (see `holdsPanel`).
  const [sheetReadyTurn, setSheetReadyTurn] = useState<number | null>(null);
  // The conversation's slot for the decision card: the worksheet pane (which holds the worksheet's
  // controller) renders the card into it.
  const [decisionSlot, setDecisionSlot] = useState<HTMLElement | null>(null);
  const [viewing, setViewingMaterial] = useState<number | null>(null);
  // 課文 (#345): the worksheet's own text, in a panel the pane fills. The panel and 教材 (the
  // conversation's material, from the header) take the same place: one closes the other.
  const [textOpen, setTextOpen] = useState(false);
  const [textSlot, setTextSlot] = useState<HTMLElement | null>(null);
  const textOpener = useRef<HTMLElement | null>(null);
  const textCloseRef = useRef<HTMLButtonElement | null>(null);
  const textPanelRef = useRef<HTMLElement | null>(null);
  const [sheetInfo, setSheetInfo] = useState<SheetInfo | null>(null);
  const setViewing = useCallback((materialId: number | null) => {
    setViewingMaterial(materialId);
    if (materialId !== null) setTextOpen(false);
  }, []);
  // Stable: the panel takes the focus whenever this changes.
  const closeViewer = useCallback(() => setViewingMaterial(null), []);
  const [labels, setLabels] = useState<Record<number, Record<string, string>>>({});
  const [target, setTarget] = useState<PrepTarget | null>(null);
  const narrow = useMediaQuery(NARROW_QUERY);
  const { containerRef, share, dragging, canResize, columns, edge, min, max, dividerProps } = useSplitResize();
  const [tab, setTab] = useState<"chat" | "sheet">(openedSheet ? "sheet" : "chat");
  const [draftBlock, setDraftBlock] = useState(openedSheet?.draftBlock);
  const clearDraftBlock = useCallback(() => setDraftBlock(undefined), []);
  useTabScrollMemory(tab);
  // Wide layout: the conversation can fold to a strip on the right edge.
  const [chatCollapsed, setChatCollapsed] = useStoredFlag(CHAT_COLLAPSED_KEY, false);
  const [newReply, setNewReply] = useState(false);
  const collapseRef = useRef<HTMLButtonElement | null>(null);
  const expandRef = useRef<HTMLButtonElement | null>(null);
  const focusAfter = useRef<"collapse" | "expand" | null>(null);
  const wasRunning = useRef(false);
  const [proposalsKey, setProposalsKey] = useState<Record<number, number>>({});
  const draftRef = useRef<HTMLTextAreaElement>(null);
  // Words put in the bar from outside it (the intro's example question); `seq` makes a repeat count.
  const [prefill, setPrefill] = useState<{ text: string; seq: number } | null>(null);
  // 修改課文 / 只選要用的段落 open here; `materialChanged`: the next try uses what was changed.
  const [fix, setFix] = useState<"edit" | "pick" | null>(null);
  const [materialChanged, setMaterialChanged] = useState(false);
  const [longSeen, setLongSeen] = useState(false);
  // 「進度」 sits in the conversation, in the last turn's place, instead of its working line, and
  // goes away once the run is done.
  const lastPanel = useRunPanel(lastTurn?.progress, lastTurn ? String(lastTurn.id) : null);
  const onLabels = useCallback((worksheetId: number, map: Record<string, string>) => {
    setLabels((prev) => ({ ...prev, [worksheetId]: map }));
  }, []);

  const turnRunning = !!session?.running;
  const foldedWide = chatCollapsed && !narrow;
  useEffect(() => {
    // A turn that finishes while the conversation is folded leaves a dot on the strip.
    if (wasRunning.current && !turnRunning && foldedWide) setNewReply(true);
    wasRunning.current = turnRunning;
  }, [turnRunning, foldedWide]);
  useEffect(() => {
    const to = focusAfter.current;
    if (!to) return;
    focusAfter.current = null;
    (to === "expand" ? expandRef : collapseRef).current?.focus();
  }, [chatCollapsed]);
  // 課文 opened: its 收起課文 takes the focus, as 教材's does, and Escape inside it closes it. A
  // DOM listener: the text is put in the panel by the pane, so React's own events from it bubble
  // through the pane, not the panel.
  const closeTextRef = useRef<() => void>(() => {});
  useEffect(() => {
    if (!textOpen) return;
    textCloseRef.current?.focus();
    const panel = textPanelRef.current;
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) closeTextRef.current();
    };
    panel?.addEventListener("keydown", onKeyDown);
    return () => panel?.removeEventListener("keydown", onKeyDown);
  }, [textOpen]);

  useWorksheetWait(
    session?.turns.some((t) => isWorksheetKind(t.kind) && t.status === "running") ?? false,
  );
  // A pop-up for a worksheet of this conversation shows it here, so the typed words stay.
  const openSheetRef = useRef<(worksheetId: number) => boolean>(() => false);
  useEffect(() => registerSheetOpener((worksheetId) => openSheetRef.current(worksheetId)), []);

  // After every hook: a load that fails must not change how many hooks run.
  if (loadError && !session) {
    return (
      <>
        <LoadError message={loadError} retry={retryLoad} />
        <p className="after-rows">
          <Link to="/prep">回我的備課</Link>
        </p>
      </>
    );
  }

  if (!session) return <Loading />;

  const running = session.running;
  const locked = running || sending;
  // The worksheet beside the conversation is being made from its settings form, or is not made
  // yet: the conversation waits for it (and the form waits for a running turn, in the pane).
  const sheetWait = sheetInfo?.running ? SHEET_MAKING : sheetInfo && !sheetInfo.generated ? SHEET_UNMADE : null;
  const chatLocked = locked || sheetWait !== null;
  const source = sourceTurn(session);
  const targets = reviseTargets(session.turns, session.source_worksheet?.id ?? null);
  const sheetIds = new Set(
    [...(source ? [source] : []), ...session.turns].flatMap((t) => (t.worksheet ? [t.worksheet.id] : [])),
  );
  // The worksheets of this conversation (the one it was opened for first), and the one the right
  // pane (and the bar) works on.
  const sheetTurns = [
    ...(source ? [source] : []),
    ...session.turns.filter((t) => isWorksheetKind(t.kind) && (t.worksheet || t.status === "running")),
  ];
  const latestSheet = sheetTurns[sheetTurns.length - 1] ?? null;
  const sheetTurn = sheetTurns.find((t) => t.id === pickedTurn) ?? latestSheet;
  const split = sheetTurn !== null;
  const folded = split && !narrow && chatCollapsed; // conversation folded to the strip
  const textShown = split && textOpen;
  const compactHead = split && !narrow; // the header's settings sit in a disclosure beside the worksheet
  const currentSheet = sheetTurn?.worksheet ?? null;
  // 依這份學習單做課堂活動 (#351): any finished worksheet beside the conversation, the one it was
  // opened for included. The plan reads that worksheet's material, so none is needed here.
  const activitySource = sheetTurn?.status === "done" && currentSheet && !currentSheet.running ? currentSheet.id : null;
  const reviseSuggestions = memory.items.filter(
    (c) => c.source === "block_revise" && c.worksheet_id !== null && sheetIds.has(c.worksheet_id),
  );

  /** 回上一步: the home page's chat window this conversation started from, filled in as it was. */
  function goBack() {
    if (!session) return;
    const restore = loadOrigin(id) ?? draftFromSession(session);
    const draft = isHomeTool(restore.clicked?.tool)
      ? restore
      : { ...restore, clicked: { tool: startToolOf(restore) } };
    navigate("/", { state: { restore: draft } satisfies HomeRestore });
  }

  /** 用同一篇做…: the other kinds of worksheet, asked in the home page's chat window. */
  const sheetOutput =
    sheetInfo?.output ?? (sheetTurn?.kind === "vocabulary" || sheetTurn?.kind === "pattern" ? sheetTurn.kind : null);
  const thisKind: SheetKind = sheetOutput === "vocabulary" || sheetOutput === "pattern" ? sheetOutput : "reading";

  function makeOther(kind: SheetKind) {
    if (!session?.material) return;
    navigate(startLink("worksheet").to, {
      state: { restore: sameArticleDraft(session, session.material, kind) } satisfies HomeRestore,
    });
  }

  /** The material's text was edited: its paragraphs may be others now, so the selection is checked. */
  async function afterEdit(detail: { paragraphs: Array<{ id: string }> }) {
    const now = session?.options?.paragraph_ids ?? [];
    const still = now.filter((pid) => detail.paragraphs.some((p) => p.id === pid));
    setMaterialChanged(true);
    if (now.length > 0 && still.length !== now.length) {
      apply(await api.putPrepMaterialSelection(id, still.length > 0 ? still : null));
    } else {
      apply(await api.getPrepSession(id));
    }
  }

  async function afterPick(ids: string[] | null) {
    apply(await api.putPrepMaterialSelection(id, ids));
    setMaterialChanged(true);
  }

  /** 「在左邊看」: this worksheet becomes the one beside the conversation (a tab of its own on a narrow screen). */
  function showSheet(turnId: number) {
    setPickedTurn(turnId);
    if (narrow) setTab("sheet");
  }

  /** A change in 「這一輪改了」: the preview scrolls to that block. */
  function showBlock(blockId: string) {
    if (narrow) setTab("sheet");
    setTimeout(() => scrollToBlock(blockId), narrow ? 80 : 0);
  }

  function showSheetTab(blockId?: string | null) {
    setTab("sheet");
    if (blockId) setTimeout(() => scrollToBlock(blockId), 80);
  }

  /** The pane's 課文 button: the panel opens (closing 教材) or closes, and focus comes back to the button. */
  function toggleText(opener: HTMLElement) {
    textOpener.current = opener;
    if (textOpen) {
      closeText();
      return;
    }
    setViewingMaterial(null);
    setTextOpen(true);
  }

  function closeText() {
    setTextOpen(false);
    const opener = textOpener.current;
    if (opener?.isConnected) setTimeout(() => opener.focus(), 0);
  }
  closeTextRef.current = closeText;

  // The worksheet's own answer first: its text may have been replaced since the conversation began.
  const references = (sheetInfo?.materialExam ?? session.material_exam)?.references;
  const viewedReference = references?.find((r) => r.id === viewing);
  // In the conversation's header; with the conversation out of sight (folded, or behind the
  // worksheet's tab), above the worksheet.
  const chatHidden = (split && narrow && tab !== "chat") || folded;
  const referenceRow = (
    <ExamReferences
      references={references}
      open={viewing}
      onToggle={(materialId) => setViewing(viewing === materialId ? null : materialId)}
    />
  );

  openSheetRef.current = (worksheetId) => {
    const made = [...(session?.turns ?? [])].reverse().find((t) => isWorksheetKind(t.kind) && t.worksheet?.id === worksheetId);
    const turnId = made?.id ?? (session?.source_worksheet?.id === worksheetId ? SOURCE_TURN_ID : null);
    if (turnId === null) return false;
    showSheet(turnId);
    // Narrow, or with the conversation folded, 教材 lies over the worksheet; narrow, 課文 does too.
    if (narrow || folded) setViewing(null);
    if (narrow) setTextOpen(false);
    return true;
  };

  function onProposal(worksheetId: number) {
    setProposalsKey((prev) => ({ ...prev, [worksheetId]: (prev[worksheetId] ?? 0) + 1 }));
  }

  /** Whether this turn's 「進度」 panel shows (then its own working lines stay quiet). */
  function panelShown(turn: PrepTurn) {
    return turn.id === lastTurn?.id && lastPanel.visible && !!turn.progress;
  }

  /**
   * The pane's panel keeps its steps, all done, until the sheet it makes is on screen (then it goes
   * away in that same frame), so the panel, a loading line and the sheet never stack.
   */
  function holdsPanel(turn: PrepTurn) {
    return panelShown(turn) && turn.progress?.status === "done" && ownsPane(turn) && sheetReadyTurn !== turn.id;
  }

  /** The panel is still the run's live status (steps running or failed), so working lines stay quiet. */
  function stepsShown(turn: PrepTurn) {
    return panelShown(turn) && (turn.progress?.status !== "done" || holdsPanel(turn));
  }

  /** A worksheet turn's 「進度」 panel shows in the right pane, beside the sheet it makes. */
  function ownsPane(turn: PrepTurn) {
    return isWorksheetKind(turn.kind) && turn.kind !== "kit" && turn.id === sheetTurn?.id;
  }

  const resultActions = { send, showSheet, showSheetTab, showBlock, undoTurn, afterVersionRestore, setViewing, setFix, goBack, refresh: refreshSession };

  return (
    <div
      ref={containerRef}
      className={`prep-session${viewing !== null ? " with-viewer" : ""}${split ? " is-split" : ""}${dragging ? " is-resizing" : ""}${folded ? " is-chat-folded" : ""}${textShown ? " has-text" : ""}`}
      style={
        split && !narrow
          ? { gridTemplateColumns: folded ? (textShown ? TEXT_FOLDED_COLUMNS : FOLDED_COLUMNS) : columns }
          : undefined
      }
    >
      {split && narrow && (
        <Tabs
          label="對話或學習單"
          tabs={SPLIT_TABS}
          current={tab}
          idPrefix={ids}
          panelId={(pane) => `${ids}-pane-${pane}`}
          className="prep-split-tabs"
          tabClassName=""
          onChange={setTab}
        />
      )}
      {sheetTurn && (
        <PrepSessionSheet
          ids={ids}
          narrow={narrow}
          tab={tab}
          turns={session.turns}
          selection={{ sheetTurn, sheetTurns, setPickedTurn, targets }}
          progress={{
            showPanel: panelShown(sheetTurn) && ownsPane(sheetTurn),
            showSteps: stepsShown(sheetTurn),
            holdPanel: holdsPanel(sheetTurn),
            onPanelClose: lastPanel.close,
            onRefresh: refreshSession,
            onReady: setSheetReadyTurn,
          }}
          editor={{
            editFlush, locked, flash, onLabels, proposalsKey, target, undone,
            draftBlock: currentSheet?.id === openedSheet?.worksheetId ? draftBlock : undefined,
            onDraftBlockHandled: clearDraftBlock,
            decisionSlot,
            onShowSheet: () => setTab("sheet"),
            onDecisionSettled: () => setTimeout(() => draftRef.current?.focus(), 0),
            onTarget: (next) => {
              setTarget(next);
              setTab("chat");
              setTimeout(() => draftRef.current?.focus(), 0);
            },
          }}
          text={{ open: textShown, slot: textSlot, panelId: `${ids}-text`, onToggle: toggleText }}
          references={chatHidden ? referenceRow : null}
          onInfo={setSheetInfo}
        />
      )}

      {textShown && (
        // Beside the worksheet when the conversation is folded (the full editor page's layout);
        // otherwise it lies over the conversation, as 教材 does, or over the page on a narrow screen.
        <aside id={`${ids}-text`} className="material-viewer prep-text" aria-label="課文" ref={textPanelRef}>
          <div className="material-viewer-head">
            <h2>課文</h2>
            <button type="button" className="text-link is-plain" ref={textCloseRef} onClick={closeText}>
              收起課文
            </button>
          </div>
          <div ref={setTextSlot} />
        </aside>
      )}

      {split && !narrow && !folded && (
        <div
          className="prep-split-divider"
          role="separator"
          aria-orientation="vertical"
          aria-label="調整對話與學習單的寬度"
          aria-controls={`${ids}-pane-sheet`}
          aria-valuenow={Math.round(share)}
          aria-valuemin={Math.ceil(min)}
          aria-valuemax={Math.floor(max)}
          aria-valuetext={`學習單 ${Math.round(share)}%，對話 ${100 - Math.round(share)}%`}
          aria-disabled={canResize ? undefined : true}
          data-edge={edge ?? undefined}
          title="拖曳調整寬度；按兩下或 Enter 還原"
          tabIndex={canResize ? 0 : -1}
          {...dividerProps}
        />
      )}

      {folded && (
        <aside className="prep-chat-strip" aria-label="對話">
          <button
            type="button"
            className="material-pane-open prep-chat-open"
            ref={expandRef}
            aria-expanded={false}
            aria-controls={`${ids}-pane-chat`}
            onClick={() => {
              focusAfter.current = "collapse";
              setNewReply(false);
              setChatCollapsed(false);
            }}
          >
            <Icon name="speech" />
            <span className="rail-label">展開對話</span>
            {newReply && (
              <span className="prep-chat-new" role="status" aria-label="有新回覆">
                <span className="prep-chat-dot" aria-hidden="true" />
              </span>
            )}
          </button>
        </aside>
      )}

      <section
        id={`${ids}-pane-chat`}
        className="prep-split-chat"
        aria-label="對話"
        {...(split && narrow ? { role: "tabpanel", "aria-labelledby": `${ids}-tab-chat` } : {})}
        hidden={(split && narrow && tab !== "chat") || folded}
      >
        <PrepSessionHead
          ids={ids}
          session={session}
          locked={chatLocked}
          lesson={sheetInfo?.lesson ?? null}
          compactHead={compactHead}
          collapseRef={collapseRef}
          onCollapse={() => {
            focusAfter.current = "expand";
            setChatCollapsed(true);
          }}
          context={{ classes, templates }}
          actions={{ apply, setViewing, setFix }}
          references={chatHidden ? null : referenceRow}
        />

        {session.source_worksheet && session.turns.length === 0 && (
          <SourceIntro
            draftReview={session.source_worksheet.entry === "draft_review"}
            made={sheetInfo?.generated ?? true}
            disabled={chatLocked}
            onAsk={(text) => {
              setPrefill((p) => ({ text, seq: (p?.seq ?? 0) + 1 }));
              setTimeout(() => draftRef.current?.focus(), 0);
            }}
          />
        )}
        <ol className="prep-turns" aria-label="備課對話">
          {session.turns.map((turn) => {
            const worksheetId = targets.get(turn.id) ?? null;
            return (
              <li key={turn.id} id={`prep-turn-${turn.id}`} className="prep-turn">
                <p className="prep-request">
                  <span className="sr-only">你：</span>
                  <span className="prep-bubble">{turn.request}</span>
                </p>
                <PrepImageThumbs sessionId={id} images={turn.images} />
                <section className="prep-result" aria-label={`${KIND_LABEL[turn.kind]}（第 ${turn.seq} 則）`}>
                  {panelShown(turn) && turn.progress && !ownsPane(turn) && (
                    <RunProgressPanel
                      progress={turn.progress}
                      error={turn.error}
                      onClose={lastPanel.close}
                      onCancelled={refreshSession}
                      className="prep-turn-progress"
                      leaveNote={Boolean(turn.worksheet)}
                    />
                  )}
                  <TurnResult
                    session={session}
                    turn={turn}
                    stepsShown={stepsShown(turn)}
                    locked={chatLocked}
                    materialChanged={materialChanged}
                    worksheet={{ sheetTurnId: sheetTurn?.id, worksheetId, labels: worksheetId ? labels[worksheetId] : undefined, split, narrow }}
                    actions={resultActions}
                  />
                </section>
                <MemorySuggestionCards
                  items={memory.items.filter((c) => c.prep_turn_id === turn.id)}
                  onDone={memory.drop}
                  onRemembered={memory.reload}
                />
              </li>
            );
          })}
        </ol>
        {session.comparing && (
          <p className="prep-comparing" role="note">
            目前正在比較不同的 AI 模型，完成後歡迎告訴我們結果好不好用。
          </p>
        )}
        {/* With the conversation, not in the sticky bar: it scrolls away with the turns. */}
        <p className="prep-disclaimer">{AI_DISCLAIMER}</p>
        <div ref={setDecisionSlot} />

        {session.material &&
          !longSeen &&
          !running &&
          session.material_selected == null &&
          isLongMaterial(session.material_paragraphs) && (
            <LongMaterialNotice
              paragraphs={session.material_paragraphs!}
              disabled={chatLocked}
              onEdit={() => setFix("edit")}
              onPick={() => setFix("pick")}
              onGo={() => setLongSeen(true)}
            />
          )}

        {activitySource !== null && (
          <div className="prep-next">
            <p className="prep-next-label">接下來可以：</p>
            <div className="prep-chips" role="group" aria-label="接下來可以">
              <button
                type="button"
                className="prep-chip"
                disabled={chatLocked}
                onClick={() => void send({ kind: "activity", request: ACTIVITY_FROM_WORKSHEET, worksheet_id: activitySource })}
              >
                {ACTIVITY_FROM_WORKSHEET}
              </button>
              {session.material &&
                SHEET_KINDS.filter(({ kind }) => kind !== thisKind).map(({ kind }) => (
                  <button key={kind} type="button" className="prep-chip" disabled={chatLocked} onClick={() => makeOther(kind)}>
                    {SAME_ARTICLE[kind]}
                  </button>
                ))}
            </div>
          </div>
        )}

        <PrepComposer
          id={id}
          ids={ids}
          draftRef={draftRef}
          prefill={prefill}
          target={target}
          setTarget={setTarget}
          canAttach={hasWorksheet(session)}
          currentSheet={!split || narrow ? currentSheet : null}
          selection={{ sheetTurn, latestSheet }}
          status={{ running, sending, locked: chatLocked, error: sendError ?? (following ? pollError : null), waitLine: sheetWait }}
          actions={{ send, setSending, setSendError, onProposal }}
          suggestions={{ ...memory, items: reviseSuggestions }}
        />
      </section>

      {viewing !== null && (
        <MaterialViewer
          mode="panel"
          materialId={viewing}
          open
          onClose={closeViewer}
          only={viewing === session.material?.id ? session.options?.paragraph_ids : null}
          heading={viewedReference?.label}
          closeLabel={viewedReference ? "關閉" : undefined}
        />
      )}
      {fix === "edit" && session.material && (
        <MaterialTextDialog
          materialId={session.material.id}
          from="prep_session"
          onClose={() => setFix(null)}
          onSaved={afterEdit}
          otherWay={{ label: `${BACK_STEP}，${CHANGE_MATERIAL}`, onClick: goBack }}
        />
      )}
      {fix === "pick" && session.material && (
        <ParagraphPickerDialog
          materialId={session.material.id}
          initial={session.options?.paragraph_ids ?? null}
          onClose={() => setFix(null)}
          onSave={afterPick}
        />
      )}
    </div>
  );
}
