import type { CreatePrepTurnRequest, PrepSession, PrepTurn } from "../../api/types";
import { MannaWorking } from "../common";
import { MaterialFixButtons } from "../material/LongMaterial";
import { REGENERATE, RETRY } from "../../lib/longMaterial";
import { ActivityDownload, KitDownload } from "./KitDownload";
import { RatingBar } from "./RatingBar";
import { SiopCheckPanel } from "./SiopCheckPanel";
import { ActivityCard } from "./ActivityCard";
import { ChatCard } from "./ChatCard";
import { AskCard, ResourcesCard, ReviseCard, WorksheetTurnCard } from "./TurnCards";
import {
  WORKING_LINE,
  activityOf,
  answerOf,
  chatResult,
  isWorksheetKind,
  replyOf,
  resourcesOf,
} from "../../lib/prep";

export function TurnResult({
  session,
  turn,
  stepsShown,
  locked,
  worksheet: { sheetTurnId, worksheetId, split, narrow, labels },
  materialChanged,
  actions: { send, showSheet, showSheetTab, showBlock, undoTurn, afterVersionRestore, setViewing, setFix, goBack, refresh },
}: {
  session: PrepSession;
  turn: PrepTurn;
  stepsShown: boolean;
  locked: boolean;
  worksheet: {
    sheetTurnId: number | undefined;
    worksheetId: number | null;
    labels: Record<string, string> | undefined;
    split: boolean;
    narrow: boolean;
  };
  materialChanged: boolean;
  actions: {
    send: (body: CreatePrepTurnRequest) => Promise<boolean>;
    showSheet: (turnId: number) => void;
    showSheetTab: (blockId?: string | null) => void;
    showBlock: (blockId: string) => void;
    undoTurn: (turnId: number) => Promise<void>;
    afterVersionRestore: () => void;
    setViewing: (id: number) => void;
    setFix: (kind: "edit" | "pick") => void;
    goBack: () => void;
    /** After a part of a 課堂活動 is saved: the page reads the session again. */
    refresh: () => void;
  };
}) {
  const id = session.id;
  /** The worksheet turn in the conversation: a line, not the preview (that is beside it). */
  function sheetSummary() {
    return (
      <WorksheetTurnCard
        turn={turn}
        current={sheetTurnId === turn.id}
        split={split}
        narrow={narrow}
        onShow={() => showSheet(turn.id)}
      />
    );
  }
  function failed() {
    const hasMaterial = !!session.material;
    return (
      <div className="prep-failed" role="alert">
        <p>{turn.error || "這一步沒有成功。"}</p>
        {materialChanged && <p className="quiet-note">課文已更新，按「{REGENERATE}」就會用新的課文。</p>}
        <MaterialFixButtons
          disabled={locked}
          onBack={goBack}
          onEdit={hasMaterial ? () => setFix("edit") : undefined}
          onPick={hasMaterial && (session.material_paragraphs ?? 0) > 1 ? () => setFix("pick") : undefined}
          onRetry={() => void send({ kind: turn.kind, request: turn.request })}
          retryLabel={materialChanged ? REGENERATE : RETRY}
        />
      </div>
    );
  }

  // 教學套件: the activity plan and the tiered worksheet, one download for both.
  if (turn.kind === "kit") {
    const kitPlan = activityOf(turn);
    return (
      <div className="prep-kit">
        {turn.status !== "failed" && (
          <KitDownload sessionId={id} turnId={turn.id} ready={turn.status === "done"} />
        )}
        {kitPlan ? (
          <ActivityCard
            plan={kitPlan}
            interactionId={turn.interaction_id}
            edit={{ sessionId: id, turnId: turn.id, locked, refresh, editedAt: turn.plan_edited_at }}
          />
        ) : (
          turn.status === "running" &&
          !stepsShown && (
            <MannaWorking className="manna-label prep-working">
              Manna 正在規劃教學活動…
            </MannaWorking>
          )
        )}
        {(turn.worksheet || turn.status === "running") && sheetSummary()}
        {turn.status === "failed" && failed()}
        <SiopCheckPanel sessionId={id} turn={turn} quiet={stepsShown} />
        {turn.rateable && <RatingBar sessionId={id} turn={turn} />}
      </div>
    );
  }
  if (isWorksheetKind(turn.kind) && (turn.status !== "failed" || turn.worksheet)) {
    return (
      <>
        {sheetSummary()}
        {turn.status === "failed" && failed()}
        <SiopCheckPanel sessionId={id} turn={turn} quiet={stepsShown} />
        {turn.rateable && <RatingBar sessionId={id} turn={turn} />}
      </>
    );
  }
  if (turn.status === "failed") return failed();
  if (turn.status === "running") {
    if (stepsShown) return null;
    return (
      <MannaWorking className="manna-label prep-working">
        {WORKING_LINE}
      </MannaWorking>
    );
  }
  const plan = activityOf(turn);
  if (plan) {
    // 課堂活動: the whole plan as one DOCX, above it as the kit's download is.
    return (
      <div className="prep-kit">
        <ActivityDownload sessionId={id} turnId={turn.id} />
        <ActivityCard plan={plan} interactionId={turn.interaction_id} edit={{ sessionId: id, turnId: turn.id, locked, refresh, editedAt: turn.plan_edited_at }} />
        <SiopCheckPanel sessionId={id} turn={turn} quiet={stepsShown} />
        {turn.rateable && <RatingBar sessionId={id} turn={turn} />}
      </div>
    );
  }
  const resources = resourcesOf(turn);
  if (resources) return <ResourcesCard resources={resources} onOpenMaterial={setViewing} />;
  const chat = chatResult(turn);
  if (chat) {
    return (
      <ChatCard
        result={chat}
        interactionId={turn.interaction_id}
        disabled={locked}
        onFollowUp={(q) => void send({ kind: "chat", request: q })}
        onUndo={() => undoTurn(turn.id)}
        worksheetId={worksheetId ?? null}
        onVersionRestored={afterVersionRestore}
        onShowBlock={showBlock}
        onShowSheet={narrow ? showSheetTab : undefined}
      />
    );
  }
  const answer = answerOf(turn);
  if (answer) {
    return (
      <AskCard
        result={answer}
        interactionId={turn.interaction_id}
        disabled={locked}
        onFollowUp={(q) => void send({ kind: "chat", request: q })}
      />
    );
  }
  const reply = replyOf(turn);
  if (reply) {
    return (
      <ReviseCard result={reply} labels={labels} interactionId={turn.interaction_id} />
    );
  }
  return <p className="quiet-note">沒有內容。</p>;
}
