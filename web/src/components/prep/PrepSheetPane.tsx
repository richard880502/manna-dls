import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type MutableRefObject } from "react";
import { createPortal } from "react-dom";
import { ErrorText, Loading } from "../common";
import { DecisionCard } from "./DecisionCard";
import { DraftCheckSide, sheetBlockNames } from "../draftReview/DraftCheckSide";
import { SideTabs, sidePanelProps, sideTabId, type SideView } from "../draftReview/SideTabs";
import { useBlockSpot } from "../../lib/useBlockSpot";
import { WorksheetWorkspace, type WorkspaceChat } from "../worksheet/workspace/WorksheetWorkspace";
import { useFlushOnUnmount, useWorksheet } from "../worksheet/useWorksheet";

/** Saves what is pending and answers why it could not (null: all saved). Registered by the pane. */
export type SheetFlush = () => Promise<string | null>;

/**
 * The worksheet beside the prep conversation: the workspace (always editable), with the rules that
 * keep it and the chat from stepping on each other. While a chat turn runs it is read-only; when
 * that ends (or a new version arrives) the worksheet is read again so the new version shows;
 * pending edits are saved when the page asks (`flushRef`, before a message is sent) and when the
 * pane goes away.
 */
export function PrepSheetPane({
  worksheetId,
  chat,
  versionKey,
  flushRef,
  waiting = false,
  onReady,
  decisionSlot,
  onShowSheet,
  onDecisionSettled,
}: {
  worksheetId: number;
  chat: WorkspaceChat;
  /** Changes when the conversation learned of a new version of this worksheet. */
  versionKey: string;
  flushRef: MutableRefObject<SheetFlush | null>;
  /** The turn's 「進度」 panel is still on screen above: no loading line of our own. */
  waiting?: boolean;
  /** Called once the worksheet is on screen (or could not be loaded), in the same frame. */
  onReady?: () => void;
  /** The conversation's slot for the decision card (null: nowhere to put it). */
  decisionSlot?: HTMLElement | null;
  /** The card's 「我自己寫」: the page shows the worksheet (a tab of its own on a narrow screen). */
  onShowSheet?: () => void;
  /** The card went away by her answer and none follows: where the focus goes. */
  onDecisionSettled?: () => void;
}) {
  const ws = useWorksheet(worksheetId);
  // A worksheet made from 初稿檢核 can show that check in this column instead of the worksheet (the
  // conversation takes the other half, so there is no room for a third column).
  const sideIds = useId();
  const [view, setView] = useState<SideView>("main");
  const [checkOpened, setCheckOpened] = useState(false);
  const checkSlot = useRef<HTMLDivElement>(null);
  const spot = useBlockSpot();
  const { highlight: chatLit } = chat;
  const lit = useMemo(() => new Set([...chatLit, ...spot.lit]), [chatLit, spot.lit]);

  // A chat turn changed blocks: the page scrolls to them and lights them, which is only seen with
  // the worksheet showing, so the column goes back to it. Focus that was in the check goes to the
  // 學習單 tab rather than falling back to the page when the check is hidden.
  const shownLit = useRef(chatLit);
  useEffect(() => {
    if (chatLit === shownLit.current) return;
    shownLit.current = chatLit;
    if (chatLit.size === 0) return;
    if (checkSlot.current?.contains(document.activeElement)) document.getElementById(sideTabId(sideIds, "main"))?.focus();
    setView("main");
  }, [chatLit, sideIds]);
  const flush = ws.flush;
  useEffect(() => {
    flushRef.current = flush;
    return () => {
      if (flushRef.current === flush) flushRef.current = null;
    };
  }, [flush, flushRef]);
  useFlushOnUnmount(flush);

  // A turn ended, or a new version arrived: take it (not the first time: the load just did).
  const seen = useRef({ busy: chat.busy, versionKey });
  const { conflict, refresh, reload } = ws;
  useEffect(() => {
    const before = seen.current;
    seen.current = { busy: chat.busy, versionKey };
    if (chat.busy || (before.busy === chat.busy && before.versionKey === versionKey)) return;
    if (conflict) reload();
    else void refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when the turn or the version changes
  }, [chat.busy, versionKey]);

  // Before paint, so the page swaps its panel in the very frame the worksheet appears.
  const ready = ws.status !== "loading";
  const onReadyRef = useRef(onReady);
  useLayoutEffect(() => {
    onReadyRef.current = onReady;
  });
  useLayoutEffect(() => {
    if (ready) onReadyRef.current?.();
  }, [ready]);

  if (ws.status === "loading" && !ws.state) return waiting ? null : <Loading label="正在載入學習單…" />;
  if (ws.status === "error" || !ws.state) {
    return (
      <>
        <ErrorText message={ws.loadError ?? "找不到這份學習單。"} />
        <p className="after-rows">
          <button type="button" className="text-link is-plain" onClick={ws.reload}>
            再試一次
          </button>
        </p>
      </>
    );
  }
  if (!ws.state.generated && !ws.state.running) {
    return <p className="quiet-note">這份學習單還沒做好，做好之後就能在這裡編輯。</p>;
  }
  const draftReview = ws.state.draft_review;
  const workspace = (
    <div className="prep-sheet-wrap is-arriving">
      <WorksheetWorkspace ws={ws} chat={{ ...chat, highlight: lit }} />
    </div>
  );
  // The one thing this worksheet waits on the teacher, asked in the conversation column.
  const decision = decisionSlot
    ? createPortal(
        <DecisionCard
          ws={ws}
          worksheetId={worksheetId}
          busy={chat.busy}
          onSettled={onDecisionSettled}
          onShowBlock={(blockId) => {
            onShowSheet?.();
            setView("main");
            spot.show(blockId, 80, { fallback: () => null });
          }}
        />,
        decisionSlot,
      )
    : null;
  if (!draftReview) return <>{workspace}{decision}</>;
  return (
    <>
      <SideTabs ids={sideIds} mainLabel="學習單" view={view} checkMounted={checkOpened}
        onChange={(next) => { setView(next); if (next === "check") setCheckOpened(true); }} />
      <div className="prep-sheet-slot" hidden={view !== "main"} {...sidePanelProps(sideIds, "main")}>{workspace}</div>
      {checkOpened && (
        <div ref={checkSlot} className="prep-check-slot" hidden={view !== "check"} {...sidePanelProps(sideIds, "check")}>
          <DraftCheckSide
            source={draftReview}
            blocks={sheetBlockNames(ws.state.content)}
            onShowBlock={(blockId) => {
              // The link is in the check, which this hides: focus follows to the block (or the tab).
              setView("main");
              spot.show(blockId, 80, { fallback: () => document.getElementById(sideTabId(sideIds, "main")) });
            }}
          />
        </div>
      )}
      {decision}
    </>
  );
}
