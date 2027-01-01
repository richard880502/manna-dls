import { ClassMemory } from "../ClassMemory";
import { MemorySources } from "../MemorySources";
import { InlineConfirm } from "../InlineConfirm";
import { useState } from "react";
import { Icon } from "../Icon";
import { Link, useNavigate } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { PrepSession, UpdatePrepSessionRequest, WsTemplateSummary } from "../../api/types";
import { ErrorText } from "../common";
import { EDIT_TEXT, PICK_PARAGRAPHS, selectedLine } from "../../lib/longMaterial";
import { ClassChip, NO_CLASS_LABEL, TemplateChip } from "./ContextChips";
import { HEAD_OPEN_KEY } from "../../lib/storage";
import { useStoredFlag } from "../../lib/useStoredFlag";
import { DELETE_CONFIRM, PREP_SESSIONS_CHANGED, sessionTitle } from "../../lib/prep";
import type { ReactNode, RefObject } from "react";
import type { SchoolClass } from "../../api/types";
import { materialTitle } from "../../lib/materials";

export function PrepSessionHead({
  ids,
  session,
  locked,
  lesson = null,
  compactHead,
  collapseRef,
  onCollapse,
  context: { classes, templates },
  actions: { apply, setViewing, setFix },
  references,
}: {
  ids: string;
  session: PrepSession;
  locked: boolean;
  /** The lesson of the worksheet beside the conversation: the path leads back to its unit and to it (#345). */
  lesson?: { id: number; title: string; unit_id: number; unit_title: string } | null;
  compactHead: boolean;
  collapseRef: RefObject<HTMLButtonElement | null>;
  onCollapse: () => void;
  context: { classes: SchoolClass[] | null; templates: WsTemplateSummary[] | null };
  /** 參考資料 of the exam paper: outside 對話設定, so folding it keeps them. */
  references?: ReactNode;
  actions: {
    apply: (session: PrepSession) => void;
    setViewing: (id: number) => void;
    setFix: (kind: "edit" | "pick") => void;
  };
}) {
  const id = session.id;
  const draftReview = session.source_worksheet?.draft_review;
  const navigate = useNavigate();
  const [headOpenWide, setHeadOpenWide] = useStoredFlag(HEAD_OPEN_KEY, false);
  const headOpen = !compactHead || headOpenWide;
  const [renaming, setRenaming] = useState<string | null>(null);
  const [headError, setHeadError] = useState<string | null>(null);

  async function patch(body: UpdatePrepSessionRequest) {
    setHeadError(null);
    try {
      apply(await api.updatePrepSession(id, body));
      return true;
    } catch (err) {
      setHeadError(errorMessage(err));
      return false;
    }
  }

  async function remove() {
    setHeadError(null);
    try {
      await api.deletePrepSession(id);
      window.dispatchEvent(new Event(PREP_SESSIONS_CHANGED));
      navigate("/prep");
    } catch (err) {
      setHeadError(errorMessage(err));
    }
  }

  // The session's class or template may no longer be among the teacher's active ones (or the
  // template was made from the teacher's worksheet after this page loaded); keep it listed.
  const classOptions = [
    ...(classes ?? []),
    ...(session.class && !(classes ?? []).some((c) => c.id === session.class?.id) ? [session.class] : []),
  ];
  /** The 大題 of the exam paper used, when that can be said. */
  const section = session.material_exam?.section;
  const contextSummary = [
    session.material ? `教材：${materialTitle(session.material)}${section ? `｜${section}` : ""}` : session.topic ? `主題：${session.topic}` : null,
    classOptions.length > 0 ? `班級：${classOptions.find((c) => c.id === session.class?.id)?.name ?? NO_CLASS_LABEL}` : null,
    session.template ? `版型：${session.template.title}` : null,
  ]
    .filter(Boolean)
    .join("，");
  const templateOptions: Pick<WsTemplateSummary, "id" | "title" | "version_no">[] =
    templates && templates.length > 0 && session.template && !templates.some((t) => t.id === session.template?.id)
      ? [
          ...templates,
          { ...session.template, version_no: null },
        ]
      : (templates ?? []);

  return (
    <div className="page-head prep-head">
      <div className="prep-head-top">
        <p className="crumbs">
          <Link to="/prep">我的備課</Link>
          {draftReview && <> / <Link to={`/draft-reviews/${draftReview.review_id}`}>回 SIOP 檢核</Link></>}
          {lesson && (
            <>
              {" "}
              / <Link to={`/units/${lesson.unit_id}`}>{lesson.unit_title}</Link> /{" "}
              <Link to={`/lessons/${lesson.id}`}>{lesson.title}</Link>
            </>
          )}
        </p>
        {compactHead && (
          <button
            type="button"
            className="text-link is-plain prep-chat-fold"
            ref={collapseRef}
            aria-expanded={true}
            aria-controls={`${ids}-pane-chat`}
            onClick={onCollapse}
          >
            收起對話
          </button>
        )}
      </div>
      {renaming === null ? (
        <div className="prep-title-row">
          <h1 className={compactHead ? "is-clamped" : undefined} title={compactHead ? sessionTitle(session) : undefined}>
            {sessionTitle(session)}
          </h1>
          <button type="button" className="text-link is-plain" onClick={() => setRenaming(session.title)}>
            改名
          </button>
        </div>
      ) : (
        <form
          className="prep-rename"
          onSubmit={(e) => {
            e.preventDefault();
            const title = renaming.trim();
            if (!title || title === session.title) {
              setRenaming(null);
              return;
            }
            void patch({ title }).then((ok) => ok && setRenaming(null));
          }}
        >
          <label className="sr-only" htmlFor={`${ids}-title`}>
            備課標題
          </label>
          <input
            id={`${ids}-title`}
            type="text"
            maxLength={200}
            value={renaming}
            onChange={(e) => setRenaming(e.target.value)}
          />
          <button type="submit" className="secondary-button small-button">
            儲存
          </button>
          <button type="button" className="text-link is-plain" onClick={() => setRenaming(null)}>
            取消
          </button>
        </form>
      )}

      {compactHead && (
        <button
          type="button"
          className="prep-head-toggle"
          aria-expanded={headOpen}
          aria-controls={`${ids}-head-settings`}
          onClick={() => setHeadOpenWide(!headOpen)}
        >
          <span className="prep-head-toggle-label">
            對話設定 <Icon name={headOpen ? "chevron" : "next"} className="is-glyph" />
          </span>
          {!headOpen && <span className="prep-head-summary">{contextSummary}</span>}
        </button>
      )}
      <div
        id={`${ids}-head-settings`}
        className="prep-context"
        role="group"
        aria-label="備課情境"
        hidden={!headOpen}
      >
        {session.material ? (
          <span className="prep-context-item">
            教材：
            <button type="button" className="text-link" onClick={() => setViewing(session.material!.id)}>
              {materialTitle(session.material)}
            </button>
            {section ? (
              <span className="prep-selected">｜{section}</span>
            ) : (
              typeof session.material_selected === "number" &&
              typeof session.material_paragraphs === "number" && (
                <span className="prep-selected">，{selectedLine(session.material_selected, session.material_paragraphs)}</span>
              )
            )}
            <button type="button" className="text-link is-plain" disabled={locked} onClick={() => setFix("edit")}>
              {EDIT_TEXT}
            </button>
            {(session.material_paragraphs ?? 0) > 1 && (
              <button type="button" className="text-link is-plain" disabled={locked} onClick={() => setFix("pick")}>
                {typeof session.material_selected === "number" ? "改選段落" : PICK_PARAGRAPHS}
              </button>
            )}
          </span>
        ) : session.topic ? (
          <span className="prep-context-item">主題：{session.topic}</span>
        ) : null}
        {classOptions.length > 0 && (
          <ClassChip
            classes={classOptions}
            value={session.class?.id ?? null}
            disabled={locked}
            onChange={(classId) => void patch({ class_id: classId })}
          />
        )}
        {templateOptions.length > 0 ? (
          <TemplateChip
            id={`${ids}-template`}
            templates={templateOptions}
            value={session.template?.id ?? null}
            disabled={locked}
            onChange={(templateId) => void patch({ template_id: templateId })}
          />
        ) : session.template ? (
          <span className="prep-context-item">照我的版型：{session.template.title}</span>
        ) : null}
        <span className="prep-delete">
          {/* Says what it deletes: on a phone it sits right after the class menu (#597). */}
          <InlineConfirm
            triggerLabel="刪除這份備課"
            question={DELETE_CONFIRM}
            onConfirm={remove}
            focusAfterConfirm={() => document.getElementById("main-content")}
          />
        </span>
      </div>
      {references}
      {session.class && !session.running && <ClassMemory pendingOnly key={session.class.id} classId={session.class.id} />}
      {session.class && !session.running && <>
        <MemorySources key={session.id + "-" + session.class.id + "-" + session.turn_count}
          classId={session.class.id} target={`prep-${session.id}`} />
        {(session.preview_worksheet?.id || session.source_worksheet_id) && <MemorySources
          key={`sheet-${session.class.id}-${session.preview_worksheet?.id ?? session.source_worksheet_id}`}
          classId={session.class.id} target={`sheet-${session.preview_worksheet?.id ?? session.source_worksheet_id}`} />}
      </>}
      <ErrorText message={headError} />
    </div>
  );
}
