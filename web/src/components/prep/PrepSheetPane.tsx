import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type MutableRefObject } from "react";
import { createPortal } from "react-dom";
import type { WorksheetState, WsOutput } from "../../api/types";
import { outputOf } from "../../lib/bloom";
import { useCommunityResourcesEnabled } from "../../context/AppContext";
import type { SheetFlush } from "../../lib/prep";
import { sheetBlockNames } from "../../lib/worksheet";
import { ErrorText, Loading } from "../common";
import { Icon } from "../Icon";
import { DecisionCard } from "./DecisionCard";
import { DraftCheckSide } from "../draftReview/DraftCheckSide";
import { SideTabs, sidePanelProps, sideTabId, type SideView } from "../draftReview/SideTabs";
import { MaterialTextDialog, ParagraphPickerDialog } from "../material/LongMaterial";
import { useBlockSpot } from "../../lib/useBlockSpot";
import { WorksheetTextPanel } from "../worksheet/MaterialPane";
import { OptionsView } from "../worksheet/OptionsView";
import { ResourcesPanel } from "../worksheet/ResourcesPanel";
import { WorksheetSource } from "../worksheet/WorksheetSource";
import { SaveStatus } from "../worksheet/workspace/SaveStatus";
import { WorksheetWorkspace, type WorkspaceChat } from "../worksheet/workspace/WorksheetWorkspace";
import { useFlushOnUnmount, useWorksheet } from "../worksheet/useWorksheet";

export type { SheetFlush } from "../../lib/prep";

/** What the page needs to know of the worksheet in the pane: its lesson (for the path) and whether Manna is making it. */
export interface SheetInfo {
  lesson: WorksheetState["lesson"];
  /** What kind of worksheet it is. */
  output: WsOutput;
  running: boolean;
  /** It has content: the conversation can change it. */
  generated: boolean;
  /** Its text is a platform exam paper (#676). */
  materialExam: WorksheetState["material_exam"];
}

/** 課文 beside the conversation (#345): the page owns the panel, the pane fills it. */
export interface SheetText {
  open: boolean;
  /** The panel's body, where the pane puts the worksheet's text (null: not on the page yet). */
  slot: HTMLElement | null;
  /** The panel's id, for the button's `aria-controls`. */
  panelId: string;
  /** The 課文 button: focus comes back to it when the panel closes. */
  onToggle: (opener: HTMLElement) => void;
}

/** Why the settings form cannot generate while the conversation is busy (#345). */
export const OPTIONS_BLOCKED = "對話這一輪還在進行，等它結束後再產生學習單。";

/**
 * The worksheet beside the prep conversation: the workspace (always editable), with the rules that
 * keep it and the chat from stepping on each other. While a chat turn runs it is read-only; when
 * that ends (or a new version arrives) the worksheet is read again so the new version shows;
 * pending edits are saved when the page asks (`flushRef`, before a message is sent) and when the
 * pane goes away.
 *
 * What the full editor page had is here too (#345): 調整設定 and a worksheet not made yet show the
 * settings form in the sheet's place; 搭配資源 is a tab beside 學習單 (and SIOP 檢核, for a worksheet
 * from 初稿檢核); the 課文 button opens this worksheet's own text in the page's panel.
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
  draftBlock,
  onDraftBlockHandled,
  text,
  onInfo,
  narrow,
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
  /** The section to show on arrival from 初稿檢核. */
  draftBlock?: string;
  onDraftBlockHandled?: () => void;
  text?: SheetText;
  /** Told what the page shows of this worksheet whenever it changes, and null when the pane goes. */
  onInfo?: (info: SheetInfo | null) => void;
  /** A phone: the page's own tabs already say 學習單, so this pane's first tab says 內容. */
  narrow?: boolean;
}) {
  const ws = useWorksheet(worksheetId);
  const communityResourcesEnabled = useCommunityResourcesEnabled();
  // Besides the worksheet this column can show its 搭配資源 and, for one made from 初稿檢核, that
  // check (the conversation takes the other half, so there is no room for another column). A
  // panel is mounted the first time it is opened and then kept, so what is typed there stays.
  const sideIds = useId();
  const [view, setView] = useState<SideView>("main");
  // Load resources even before the tab is opened: the editor's blocks also show their own links.
  const [mounted, setMounted] = useState<ReadonlySet<SideView>>(() => new Set(["main", "resources"]));
  const sideSlots = useRef<HTMLDivElement>(null);
  /** 調整設定: the settings form in the sheet's place until it generates or 回到學習單. */
  const [adjusting, setAdjusting] = useState(false);
  /** 修改課文 / 只選要用的段落, from the 課文 panel or the settings form. */
  const [fix, setFix] = useState<"edit" | "pick" | null>(null);
  const { lit: spotLit, show: spotBlock } = useBlockSpot();
  const { highlight: chatLit } = chat;
  const lit = useMemo(() => new Set([...chatLit, ...spotLit]), [chatLit, spotLit]);
  useEffect(() => {
    if (!draftBlock || !ws.state?.draft_review || !ws.state.generated) return;
    onDraftBlockHandled?.();
    if (ws.state.content.blocks.some((entry) => entry.id === draftBlock && entry.enabled)) {
      spotBlock(draftBlock);
    }
  }, [draftBlock, onDraftBlockHandled, spotBlock, ws.state]);

  function choose(next: SideView) {
    setView(next);
    setMounted((open) => (open.has(next) ? open : new Set([...open, next])));
  }

  // A chat turn changed blocks: the page scrolls to them and lights them, which is only seen with
  // the worksheet showing, so the column goes back to it. Focus that was in another tab's panel goes
  // to the 學習單 tab rather than falling back to the page when that panel is hidden.
  const shownLit = useRef(chatLit);
  useEffect(() => {
    if (chatLit === shownLit.current) return;
    shownLit.current = chatLit;
    if (chatLit.size === 0) return;
    if (sideSlots.current?.contains(document.activeElement)) document.getElementById(sideTabId(sideIds, "main"))?.focus();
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

  // The page's path names the worksheet's unit and lesson, and its bar waits while Manna makes it.
  const lesson = ws.state?.lesson ?? null;
  const running = ws.state?.running ?? false;
  const generated = ws.state?.generated ?? true;
  const output = outputOf(ws.state?.settings);
  const materialExam = ws.state?.material_exam;
  const infoKey = JSON.stringify([lesson, running, generated, output, materialExam]);
  const onInfoRef = useRef(onInfo);
  useLayoutEffect(() => {
    onInfoRef.current = onInfo;
  });
  useEffect(() => {
    onInfoRef.current?.({ lesson, running, generated, output, materialExam });
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `infoKey` stands for all of them
  }, [infoKey]);
  useEffect(() => () => onInfoRef.current?.(null), []);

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
  const state = ws.state;
  const draftReview = state.draft_review;
  // The library entry the text came from: its text can be edited and paragraphs chosen.
  const libraryId = state.material.source.material_id ?? null;
  const fixes = libraryId ? { onEditText: () => setFix("edit"), onPickParagraphs: () => setFix("pick") } : {};
  // Not made yet (and not being made from a turn): the form makes it, as the full page's did.
  const options = adjusting || !state.generated;
  const views: Array<Exclude<SideView, "main">> = [
    ...(communityResourcesEnabled ? (["resources"] as const) : []),
    ...(draftReview ? (["check"] as const) : []),
  ];
  const tabbed = views.length > 0;

  const main = options ? (
    <div className="prep-sheet-options">
      <h2 className="prep-options-title">{state.generated ? "調整設定" : "做一份學習單"}</h2>
      <WorksheetSource state={state} />
      <SaveStatus ws={ws} />
      <OptionsView
        ws={ws}
        onGenerated={() => setAdjusting(false)}
        onBack={state.generated ? () => setAdjusting(false) : undefined}
        blockedReason={chat.busy ? OPTIONS_BLOCKED : null}
        {...fixes}
      />
    </div>
  ) : (
    <div className="prep-sheet-wrap is-arriving">
      <WorksheetWorkspace ws={ws} chat={{ ...chat, highlight: lit }} onAdjust={() => setAdjusting(true)} />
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
            setAdjusting(false);
            setView("main");
            spotBlock(blockId, 80, { fallback: () => null });
          }}
        />,
        decisionSlot,
      )
    : null;
  const textPanel =
    text?.open && text.slot
      ? createPortal(
          <WorksheetTextPanel
            material={state.material}
            section={state.material_exam?.section}
            onReplace={ws.saveMaterial}
            locked={state.running || ws.busy || chat.busy}
            {...fixes}
          />,
          text.slot,
        )
      : null;

  return (
    <>
      {(tabbed || text) && (
        <div className="prep-sheet-head">
          {tabbed && (
            <SideTabs
              ids={sideIds}
              mainLabel={narrow ? "內容" : "學習單"}
              views={views}
              view={view}
              mounted={mounted}
              onChange={choose}
            />
          )}
          {text && (
            <button
              type="button"
              className="text-link is-plain prep-text-toggle"
              aria-expanded={text.open}
              aria-controls={text.open ? text.panelId : undefined}
              onClick={(e) => text.onToggle(e.currentTarget)}
            >
              <Icon name="library" />
              課文
            </button>
          )}
        </div>
      )}
      {tabbed ? (
        <div ref={sideSlots}>
          <div className="prep-sheet-slot" hidden={view !== "main"} {...sidePanelProps(sideIds, "main")}>
            {main}
          </div>
          {mounted.has("resources") && views.includes("resources") && (
            <div className="prep-resources-slot" hidden={view !== "resources"} {...sidePanelProps(sideIds, "resources")}>
              <ResourcesPanel worksheetId={worksheetId} blocks={sheetBlockNames(state.content)} />
            </div>
          )}
          {mounted.has("check") && draftReview && (
            <div className="prep-check-slot" hidden={view !== "check"} {...sidePanelProps(sideIds, "check")}>
              <DraftCheckSide
                source={draftReview}
                blocks={sheetBlockNames(state.content)}
                onShowBlock={(blockId) => {
                  // The link is in the check, which this hides: focus follows to the block (or the tab).
                  setAdjusting(false);
                  setView("main");
                  spotBlock(blockId, 80, { fallback: () => document.getElementById(sideTabId(sideIds, "main")) });
                }}
              />
            </div>
          )}
        </div>
      ) : (
        main
      )}
      {decision}
      {textPanel}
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
