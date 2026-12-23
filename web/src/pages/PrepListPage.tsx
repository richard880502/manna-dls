import { shortDateTime } from "../lib/time";
import { InlineConfirm } from "../components/InlineConfirm";
import { MY_WORK_VIEW_KEY, readStored, writeStored } from "../lib/storage";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Link, useSearchParams } from "react-router";
import { api, errorMessage } from "../api/client";
import type {
  CommunityMine,
  CommunityShareState,
  PrepKind,
  PrepSessionSummary,
  StepwiseLesson,
  WorksheetSummary,
} from "../api/types";
import { ErrorText, LoadError, Loading } from "../components/common";
import { ShareDialog } from "../components/community/ShareDialog";
import { useApp } from "../context/AppContext";
import { DraftMark, WorkCard, WorkCardSkeleton, type WorkCardData } from "../components/mywork/WorkCard";
import { ShareMenu, type ShareChoice } from "../components/mywork/ShareMenu";
import { DeleteLessonDialog } from "../components/unit/DeleteDialogs";
import { STEPWISE_TAG, TIERED_NAME, TOOL_NAME } from "../lib/create";
import { stepwiseProgress, stepwiseStanding } from "../lib/sop";
import { DELETE_CONFIRM, NEXT_LABEL, PREP_SESSIONS_CHANGED, SOURCE_SHEET_LABEL, sessionTitle, sheetLabel } from "../lib/prep";
import { LEVEL_LABEL } from "../lib/worksheet";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { MetaList } from "../components/MetaList";
import { NewPrepMenu } from "../components/shell/NewPrepMenu";

/** The filter chips. 學習單 covers every worksheet-making kind and the standalone worksheets. */
type Filter = "all" | "worksheet" | "activity" | "ask" | "stepwise";
const FILTERS: { key: Filter; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "worksheet", label: "學習單" },
  { key: "activity", label: "課堂活動" },
  { key: "ask", label: "問 Manna" },
  { key: "stepwise", label: STEPWISE_TAG },
];
const isFilter = (v: string | null): v is Filter => FILTERS.some((f) => f.key === v);

const WORKSHEET_KINDS: readonly PrepKind[] = ["worksheet", "comprehension", "tiered", "vocabulary", "pattern", "kit", "assessment", "revise"];

/**
 * A conversation opened for a worksheet (用對話修改) stands for that worksheet: while it has no turn
 * other than chats about it (none, or only chats), it is a 學習單 row.
 */
const isWorksheetRow = (s: PrepSessionSummary) =>
  s.source_worksheet_id != null && s.kinds.every((k) => k === "chat");

/** Every filter a session falls under: one for each kind of step it has (none: only under 全部). */
const filtersOfSession = (s: PrepSessionSummary): Filter[] =>
  isWorksheetRow(s) ? ["worksheet"] : [...new Set(s.kinds.map(filterOfKind).filter((f) => f !== null))];

/** Which filter a kind of step falls under (null: only under 全部). */
const filterOfKind = (kind: PrepKind): Filter | null => {
  if (WORKSHEET_KINDS.includes(kind)) return "worksheet";
  if (kind === "activity") return "activity";
  // 問 Manna: a chat (what the home page's typed words start now), or an earlier ask.
  if (kind === "ask" || kind === "chat") return "ask";
  return null;
};

/** Where a kind's filter sits among the chips (no filter of its own: after all of them). */
const filterRank = (kind: PrepKind) => {
  const f = filterOfKind(kind);
  return f === null ? FILTERS.length : FILTERS.findIndex((x) => x.key === f);
};

/**
 * The tag on a row, in the tools' visible names (TOOL_NAME; TOOL_CHIP is wire-only). A revise turn
 * does not say what it revised: 學習單.
 */
const KIND_TAG: Record<PrepKind, string> = {
  comprehension: TOOL_NAME.comprehension,
  tiered: TIERED_NAME,
  vocabulary: NEXT_LABEL.vocabulary,
  pattern: NEXT_LABEL.pattern,
  activity: TOOL_NAME.activity,
  kit: TOOL_NAME.kit,
  worksheet: TOOL_NAME.worksheet,
  assessment: NEXT_LABEL.assessment,
  resources: NEXT_LABEL.resources,
  ask: "問 Manna",
  revise: "學習單",
  chat: "問 Manna",
};

/** 卡片 (the default) or 清單; the choice is kept on this browser. */
type View = "cards" | "list";
const VIEWS: { key: View; label: string }[] = [
  { key: "cards", label: "卡片" },
  { key: "list", label: "清單" },
];

function loadView(): View {
  return readStored(MY_WORK_VIEW_KEY) === "list" ? "list" : "cards";
}

type Item =
  | { type: "session"; key: string; at: string; filters: Filter[]; session: PrepSessionSummary }
  | { type: "worksheet"; key: string; at: string; filters: Filter[]; worksheet: WorksheetSummary }
  | { type: "lesson"; key: string; at: string; filters: Filter[]; lesson: StepwiseLesson };

/**
 * What tells a session from another of the same name, besides its type and date: the material
 * (only when it is not just the title again), or the topic when there is no material, and the
 * class.
 */
function sessionDetail(s: PrepSessionSummary): string[] {
  const title = sessionTitle(s);
  const material = s.material ? s.material.title.trim() || "未命名教材" : null;
  let about: string | null = null;
  if (material !== null) {
    if (material !== title) about = `教材：${material}`;
  } else if (s.topic && s.topic.trim() !== title) {
    about = `主題：${s.topic}`;
  }
  return [about, s.class ? s.class.name : null].filter((p): p is string => Boolean(p));
}

function worksheetDetail(w: WorksheetSummary): string[] {
  return [
    w.lesson ? `${w.lesson.unit_title} / ${w.lesson.title}` : null,
    w.generated ? (w.levels.length > 1 ? w.levels.map((l) => LEVEL_LABEL[l]).join("、") : "已產生") : "還沒產生",
  ].filter((p): p is string => Boolean(p));
}

/** The list view's line for a lesson: its unit and where it stands (a card says the latter on its preview). */
const lessonDetail = (l: StepwiseLesson): string[] => [l.unit_title, stepwiseProgress(l.next_step)];

/**
 * 草稿: what is not done yet. A 逐步設計 lesson with a step still empty, a worksheet not yet made;
 * a prep session is never one (its card shows what it made).
 */
function isDraft(item: Item): boolean {
  if (item.type === "lesson") return item.lesson.next_step !== null;
  if (item.type === "worksheet") return !item.worksheet.generated;
  return false;
}

const DRAFT_ORIGIN_TAG = "來自初稿檢核";

const worksheetName = (w: WorksheetSummary) => w.title || "未命名的學習單";

/** What a card shows of an item. */
function cardOf(item: Item): WorkCardData {
  const draft = isDraft(item);
  if (item.type === "session") {
    const s = item.session;
    return {
      title: sessionTitle(s),
      href: `/prep/${s.id}`,
      tag: sessionTag(s),
      draft,
      detail: sessionDetail(s).join("，"),
      when: shortDateTime(s.updated_at),
      worksheet: s.preview_worksheet ?? null,
      text: s.preview_text ?? null,
    };
  }
  if (item.type === "lesson") {
    const l = item.lesson;
    return {
      title: l.title,
      href: `/lessons/${l.id}`,
      tag: STEPWISE_TAG,
      draft,
      // Where it stands is said once, on the preview (there is no page to show): the line under
      // the title is the unit alone.
      detail: l.unit_title,
      when: shortDateTime(l.updated_at),
      worksheet: null,
      text: stepwiseStanding(l.steps_done, l.next_step),
      textIsStatus: true,
    };
  }
  const w = item.worksheet;
  return {
    title: worksheetName(w),
    href: `/worksheets/${w.id}`,
    tag: worksheetTag(w),
    draft,
    detail: worksheetDetail(w).join("，"),
    when: shortDateTime(w.updated_at),
    // Only a generated worksheet has a first page.
    worksheet: w.generated ? { id: w.id, version_no: w.version_no } : null,
    text: null,
  };
}

const sessionTag = (s: PrepSessionSummary) =>
  s.source_worksheet_entry === "draft_review" ? DRAFT_ORIGIN_TAG
    : isWorksheetRow(s) ? TOOL_NAME.worksheet : kindTags(s) || null;

/** The tags of every kind a session has, the last step's first, each once: 「課堂活動・學習單」. */
const kindTags = (s: PrepSessionSummary) => {
  const kinds = [s.last_kind, ...s.kinds].filter((k): k is PrepKind => k !== null);
  const [first, ...rest] = kinds;
  if (first === undefined) return "";
  const tags = [KIND_TAG[first], ...rest.sort((a, b) => filterRank(a) - filterRank(b)).map((k) => KIND_TAG[k])];
  return [...new Set(tags)].join("・");
};

const worksheetTag = (w: WorksheetSummary) => w.entry === "draft_review" ? DRAFT_ORIGIN_TAG : TOOL_NAME.worksheet;

/**
 * The worksheets 分享 on an item can share, each with the name the session page gives it: a
 * worksheet's own row, or every worksheet a session made (the one it was opened for first).
 * Only made ones; none for a 課堂活動 or a question. A session the list sent no `sheets` for
 * offers the one its card shows.
 */
function shareChoices(item: Item, worksheets: WorksheetSummary[]): ShareChoice[] {
  if (item.type === "lesson") return [];
  if (item.type === "worksheet") {
    const w = worksheets.find((row) => row.id === item.worksheet.id && row.generated);
    return w ? [{ worksheet: w, label: worksheetName(w) }] : [];
  }
  const s = item.session;
  const wanted = [
    ...(s.source_worksheet_id != null ? [{ id: s.source_worksheet_id, label: SOURCE_SHEET_LABEL }] : []),
    ...(s.sheets ?? []).map((x) => ({ id: x.id, label: sheetLabel(x.seq, x.kind) })),
  ];
  const seen = new Set<number>();
  const choices: ShareChoice[] = [];
  for (const want of wanted) {
    if (seen.has(want.id)) continue;
    const w = worksheets.find((row) => row.id === want.id && row.generated);
    if (!w) continue;
    seen.add(want.id);
    choices.push({ worksheet: w, label: want.label });
  }
  if (choices.length > 0) return choices;
  // The list sent no `sheets` (or none of them is shareable): the worksheet the card shows.
  const preview = s.preview_worksheet;
  const w = preview ? worksheets.find((row) => row.id === preview.id && row.generated) : undefined;
  return w ? [{ worksheet: w, label: worksheetName(w) }] : [];
}

const time = (iso: string) => {
  const t = Date.parse(iso);
  return Number.isNaN(t) ? 0 : t;
};

/**
 * 我的備課: every prep session, every worksheet made outside one and every 逐步設計 lesson, newest
 * first, as cards or a list. What is not done yet says 「草稿」. Every item has 刪除: a session's
 * takes its worksheets with it, and a lesson's opens the unit page's 刪除課例 dialog, which says
 * what goes with it first. While the community is on, an item with a worksheet also has 分享 (已分享
 * once shared): the dialog of 社群 → 我的分享.
 */
export function PrepListPage() {
  useDocumentTitle("我的備課");
  const { communityEnabled } = useApp();
  const [params, setParams] = useSearchParams();
  const [sessions, setSessions] = useState<PrepSessionSummary[] | null>(null);
  const [worksheets, setWorksheets] = useState<WorksheetSummary[] | null>(null);
  const [lessons, setLessons] = useState<StepwiseLesson[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Bumped by 再試一次: the lists are asked for again. */
  const [attempt, setAttempt] = useState(0);
  /** The key of the item whose 刪除 waits for 確定刪除. */
  const [confirming, setConfirming] = useState<string | null>(null);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [view, setView] = useState<View>(loadView);
  /** The share dialog's worksheet, as 我的分享 lists it. */
  const [sharing, setSharing] = useState<CommunityMine | null>(null);
  /** The item whose 分享 is reading the worksheet's share, and the item whose reading failed. */
  const [opening, setOpening] = useState<string | null>(null);
  const [shareError, setShareError] = useState<{ key: string; message: string } | null>(null);
  /** Bumped by every 分享: only the latest click's answer opens the dialog. */
  const shareRequest = useRef(0);
  /** After a delete the card (and the focused button) is gone: focus goes to the list. */
  const listRef = useRef<HTMLUListElement>(null);
  /** The lesson whose 刪除課例 dialog is open, and the 刪除 that opened it. */
  const [deletingLesson, setDeletingLesson] = useState<StepwiseLesson | null>(null);
  const lessonOpener = useRef<HTMLButtonElement | null>(null);
  // Stable (the dialog asks once, when it closes): back to 刪除 when it is still there, else the list.
  const afterLessonDialog = useCallback(
    () =>
      lessonOpener.current?.isConnected
        ? lessonOpener.current
        : (listRef.current ?? document.getElementById("main-content")),
    [],
  );

  const typeParam = params.get("type");
  const filter: Filter = isFilter(typeParam) ? typeParam : "all";

  useEffect(() => {
    let alive = true;
    Promise.all([api.listPrepSessions(), api.listWorksheets(), api.listStepwiseLessons()])
      .then(([s, w, l]) => {
        if (!alive) return;
        setSessions(s.sessions);
        setWorksheets(w);
        setLessons(l);
      })
      .catch((err: unknown) => alive && setError(errorMessage(err)));
    return () => {
      alive = false;
    };
  }, [attempt]);

  const items = useMemo<Item[] | null>(() => {
    if (sessions === null || worksheets === null || lessons === null) return null;
    const all: Item[] = [
      ...sessions.map(
        (s): Item => ({ type: "session", key: `s${s.id}`, at: s.updated_at, filters: filtersOfSession(s), session: s }),
      ),
      // A worksheet made in a prep session is that session's row, not a row of its own.
      ...worksheets
        .filter((w) => w.prep_session_id == null)
        .map((w): Item => ({ type: "worksheet", key: `w${w.id}`, at: w.updated_at, filters: ["worksheet"], worksheet: w })),
      ...lessons.map(
        (l): Item => ({ type: "lesson", key: `l${l.id}`, at: l.updated_at, filters: ["stepwise"], lesson: l }),
      ),
    ];
    return all.sort((a, b) => time(b.at) - time(a.at));
  }, [sessions, worksheets, lessons]);

  const count = (f: Filter) => (items ? items.filter((i) => f === "all" || i.filters.includes(f)).length : 0);
  const shown = items?.filter((i) => filter === "all" || i.filters.includes(filter)) ?? [];

  function retry() {
    setError(null);
    setAttempt((n) => n + 1);
  }

  function choose(f: Filter) {
    setParams(f === "all" ? {} : { type: f });
  }

  function chooseView(v: View) {
    setView(v);
    writeStored(MY_WORK_VIEW_KEY, v);
  }

  /** A session goes with every worksheet made in it; a worksheet of its own goes alone. */
  async function remove(item: Exclude<Item, { type: "lesson" }>) {
    setDeleteError(null);
    try {
      if (item.type === "session") {
        const id = item.session.id;
        await api.deletePrepSession(id);
        setSessions((rows) => rows?.filter((r) => r.id !== id) ?? null);
        setWorksheets((rows) => rows?.filter((r) => r.prep_session_id !== id) ?? null);
        window.dispatchEvent(new Event(PREP_SESSIONS_CHANGED));
      } else {
        const id = item.worksheet.id;
        await api.deleteWorksheet(id);
        setWorksheets((rows) => rows?.filter((r) => r.id !== id) ?? null);
      }
      setConfirming(null);
    } catch (err) {
      setDeleteError(errorMessage(err));
    }
  }

  async function openShare(key: string, worksheetId: number) {
    if (opening === key) return;
    const request = ++shareRequest.current;
    setShareError(null);
    setOpening(key);
    try {
      const item = await api.community.shareState(worksheetId);
      // A later click on another item wins: an earlier answer must not swap the dialog's worksheet.
      if (request === shareRequest.current) setSharing(item);
    } catch (err) {
      if (request === shareRequest.current) setShareError({ key, message: errorMessage(err) });
    } finally {
      if (request === shareRequest.current) setOpening(null);
    }
  }

  /** Shared, changed or withdrawn: every row showing that worksheet says so. */
  function shareChanged(state: CommunityShareState) {
    setWorksheets((rows) => rows?.map((w) => (w.id === state.id ? { ...w, shared: state.shared } : w)) ?? null);
    setSharing(null);
  }

  /** 分享 or 已分享, the same in both views; a session with several worksheets picks one from a menu. */
  function shareControl(item: Item) {
    const choices = communityEnabled && worksheets ? shareChoices(item, worksheets) : [];
    const [first] = choices;
    if (!first) return null;
    if (choices.length > 1 && item.type === "session") {
      return (
        <>
          <ShareMenu
            title={sessionTitle(item.session)}
            choices={choices}
            busy={opening === item.key}
            onPick={(id) => void openShare(item.key, id)}
          />
          <ErrorText message={shareError?.key === item.key ? shareError.message : null} />
        </>
      );
    }
    const w = first.worksheet;
    const name = worksheetName(w);
    return (
      <>
        <button
          type="button"
          className="secondary-button small-button"
          aria-label={w.shared ? `已分享 ${name}：分享設定` : `分享 ${name}`}
          // aria-disabled, not disabled: the button keeps focus, so closing the dialog returns to it.
          aria-disabled={opening === item.key || undefined}
          onClick={() => void openShare(item.key, w.id)}
        >
          {w.shared ? "已分享" : "分享"}
        </button>
        <ErrorText message={shareError?.key === item.key ? shareError.message : null} />
      </>
    );
  }

  /** The lesson is gone on the server, and the worksheets linked to it with it. */
  function lessonDeleted(id: number) {
    setLessons((rows) => rows?.filter((r) => r.id !== id) ?? null);
    setWorksheets((rows) => rows?.filter((w) => w.lesson?.id !== id) ?? null);
    setDeletingLesson(null);
  }

  /** What an item has besides its link: 分享 and 刪除 (a 逐步設計 lesson has no worksheet to share). */
  function tools(item: Item) {
    return (
      <>
        {shareControl(item)}
        {deleteControl(item)}
      </>
    );
  }

  /** The delete controls of an item: the same in both views. */
  function deleteControl(item: Item) {
    if (item.type === "lesson") {
      // Not the in-place confirm: a lesson takes its worksheets and 課堂紀錄 with it, so the unit
      // page's dialog says how many first.
      const lesson = item.lesson;
      return (
        <button
          type="button"
          className="secondary-button small-button is-danger"
          aria-label={`刪除 ${lesson.title}`}
          aria-haspopup="dialog"
          onClick={(event) => {
            lessonOpener.current = event.currentTarget;
            setConfirming(null);
            setDeletingLesson(lesson);
          }}
        >
          刪除
        </button>
      );
    }
    return (
      <>
        <InlineConfirm
          triggerAria={`刪除 ${item.type === "session" ? sessionTitle(item.session) : worksheetName(item.worksheet)}`}
          triggerClassName="secondary-button small-button is-danger"
          question={item.type === "session" ? DELETE_CONFIRM : "確定刪除？"}
          open={confirming === item.key}
          onOpenChange={(open) => {
            setDeleteError(null);
            setConfirming(open ? item.key : null);
          }}
          onConfirm={() => remove(item)}
          focusAfterConfirm={() => listRef.current ?? document.getElementById("main-content")}
        />
        <ErrorText message={confirming === item.key ? deleteError : null} />
      </>
    );
  }

  return (
    <>
      <div className="head-row page-head">
        <div>
          <h1>我的備課</h1>
          <p className="lead">
            你用 Manna 做過的學習單、課堂活動、問 Manna 的對話和逐步設計的課例都在這裡，最近用過的在最上面。學習單要用在班級，先放進單元的課例：在學習單頁按「連結既有課例」，或到單元頁加入。
          </p>
        </div>
        <NewPrepMenu variant="page" />
      </div>

      {error && <LoadError message={error} retry={retry} />}
      {items === null && !error && view === "list" && <Loading />}
      {items === null && !error && view === "cards" && (
        <>
          <p className="sr-only" role="status">
            載入中…
          </p>
          <ul className="work-grid" aria-hidden="true">
            {Array.from({ length: 8 }, (_, i) => (
              <WorkCardSkeleton key={i} />
            ))}
          </ul>
        </>
      )}
      {items !== null && items.length === 0 && (
        <p className="empty-line">
          還沒有作品。到<Link to="/">首頁</Link>放進一篇課文，用 Manna 做出的學習單、課堂活動和對話就會出現在這裡。
        </p>
      )}
      {items !== null && items.length > 0 && (
        <>
          <div className="mywork-bar">
            <div className="lib-chips" role="group" aria-label="作品類型">
              {FILTERS.map((f) => (
                <button
                  key={f.key}
                  type="button"
                  className="chip lib-chip"
                  aria-pressed={filter === f.key}
                  onClick={() => choose(f.key)}
                >
                  {f.label} <span className="lib-chip-count">{count(f.key)}</span>
                </button>
              ))}
            </div>
            <div className="segmented view-switch" role="group" aria-label="檢視方式">
              {VIEWS.map((v) => (
                <button key={v.key} type="button" className="segmented-option" aria-pressed={view === v.key} onClick={() => chooseView(v.key)}>
                  {v.label}
                </button>
              ))}
            </div>
          </div>
          {shown.length === 0 && (
            <p className="empty-line mywork-empty">
              這個類型還沒有作品。
              <button type="button" className="text-link" onClick={() => choose("all")}>
                看全部
              </button>
            </p>
          )}
          {shown.length > 0 && <h2 className="sr-only">作品清單</h2>}
          {shown.length > 0 && view === "cards" && (
            <ul className="work-grid" aria-label="我的備課" ref={listRef} tabIndex={-1}>
              {shown.map((item) => (
                <WorkCard key={item.key} data={cardOf(item)} tools={tools(item)} />
              ))}
            </ul>
          )}
          {shown.length > 0 && view === "list" && (
            <ul className="rows mywork-rows" aria-label="我的備課" ref={listRef} tabIndex={-1}>
              {shown.map((item) =>
                item.type === "session" ? (
                  <SessionRow key={item.key} s={item.session} tools={tools(item)} />
                ) : item.type === "lesson" ? (
                  <LessonRow key={item.key} l={item.lesson} draft={isDraft(item)} tools={tools(item)} />
                ) : (
                  <WorksheetRow key={item.key} w={item.worksheet} draft={isDraft(item)} tools={tools(item)} />
                ),
              )}
            </ul>
          )}
        </>
      )}
      {deletingLesson && (
        <DeleteLessonDialog
          lesson={deletingLesson}
          returnFocus={afterLessonDialog}
          onClose={() => setDeletingLesson(null)}
          onDeleted={() => lessonDeleted(deletingLesson.id)}
        />
      )}
      {sharing && (
        <ShareDialog
          key={sharing.id}
          item={sharing}
          onClose={() => setSharing(null)}
          onShared={shareChanged}
          onUnshared={shareChanged}
        />
      )}
    </>
  );
}


/** The row's type tag, and 「草稿」 beside it when the work is not done yet: one item of the meta line. */
function RowTags({ tag, draft }: { tag: string | null; draft: boolean }) {
  return (
    <>
      {tag && <span className="mywork-tag">{tag}</span>}
      {draft && <DraftMark />}
    </>
  );
}

function SessionRow({ s, tools }: { s: PrepSessionSummary; tools: ReactNode }) {
  const tag = sessionTag(s);
  return (
    <li className="row">
      <div>
        <h3>
          <Link to={`/prep/${s.id}`}>{sessionTitle(s)}</Link>
        </h3>
        <MetaList
          className="meta"
          items={[tag && <RowTags key="tag" tag={tag} draft={false} />, ...sessionDetail(s), shortDateTime(s.updated_at)]}
        />
      </div>
      <div className="row-tools">{tools}</div>
    </li>
  );
}

function LessonRow({ l, draft, tools }: { l: StepwiseLesson; draft: boolean; tools: ReactNode }) {
  return (
    <li className="row">
      <div>
        <h3>
          <Link to={`/lessons/${l.id}`}>{l.title}</Link>
        </h3>
        <MetaList
          className="meta"
          items={[
            <RowTags key="tag" tag={STEPWISE_TAG} draft={draft} />,
            ...lessonDetail(l),
            shortDateTime(l.updated_at),
          ]}
        />
      </div>
      <div className="row-tools">{tools}</div>
    </li>
  );
}

function WorksheetRow({ w, draft, tools }: { w: WorksheetSummary; draft: boolean; tools: ReactNode }) {
  return (
    <li className="row">
      <div>
        <h3>
          <Link to={`/worksheets/${w.id}`}>{worksheetName(w)}</Link>
        </h3>
        <MetaList
          className="meta"
          items={[
            <RowTags key="tag" tag={worksheetTag(w)} draft={draft} />,
            ...worksheetDetail(w),
            shortDateTime(w.updated_at),
          ]}
        />
      </div>
      <div className="row-tools">{tools}</div>
    </li>
  );
}
