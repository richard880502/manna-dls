import { useEffect, useId, useRef, useState } from "react";
import { useLocation } from "react-router";
import { api } from "../../api/client";
import { type HomeTool } from "../../lib/create";
import {
  carriedArticle,
  emptyHomeDraft,
  loadHomeDraft,
  saveHomeDraft,
  type HomeDraft,
  type HomeRestore,
} from "../../lib/longMaterial";
import { HOME_Q, isChatTool, isHomeTool, startToolOf, type ChatTool } from "../../lib/start";
import { loadReviewDraft, type ReviewDraft } from "../../lib/reviewStart";
import { SECTION_CHANGE, SECTION_DROP, rangeValue } from "../../lib/examSections";
import { materialTitle } from "../../lib/materials";
import { scrollToEl } from "../../lib/scroll";
import { useLoad } from "../../lib/useLoad";
import { PrepCards } from "../home/PrepCards";
import { ExamSectionDialog } from "../library/ExamSections";
import { GuidedStart } from "./GuidedStart";
import { ReviewStart } from "./ReviewStart";

/**
 * Which tool the window opens with, read once: the draft saved for this history entry decides it —
 * its tile when that is a home tool, else nothing chosen — and only when there is no saved draft does
 * the router state (回上一步's draft, or a tile that was named) decide. A review draft kept for the
 * entry is checked before this (see `initialTool`'s caller): it means the review tool.
 */
function initialTool(saved: HomeDraft | null, state: unknown): ChatTool | null {
  if (saved) {
    const tool = saved.clicked?.tool;
    return isHomeTool(tool) ? tool : null;
  }
  const restore = (state as HomeRestore | null)?.restore;
  // A draft without a tool (選大題 on 平台教材) asks the first question, with its article attached.
  if (restore) return restore.clicked?.tool ? startToolOf(restore) : null;
  const startTool = (state as HomeRestore | null)?.startTool;
  return isChatTool(startTool) ? startTool : null;
}

/**
 * The home page's chat window (issue #321): 「今天想準備什麼？」 and the questions that follow, one
 * conversation in one panel. Manna asks, the teacher answers by pressing an option, her answer stays
 * in the conversation as her own bubble. The first question has only the four tiles; the words typed
 * inside a tool are kept for the tool chosen next. Only when generation starts does the page change.
 */
export function HomeChat() {
  const ids = useId();
  const location = useLocation();
  const units = useLoad(api.listUnits);
  const panelRef = useRef<HTMLDivElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  /** The draft this entry was left with, read once: it decides what the window opens with. */
  const [saved] = useState<HomeDraft | null>(() => loadHomeDraft(location.key));
  /** Whether this entry has a draft in storage: one it had at mount, or one the saving effect wrote. */
  const kept = useRef(saved !== null);
  /** A review draft kept for the entry at mount: the window opens on the review tool. */
  const [reviewKept] = useState<ReviewDraft | null>(() => loadReviewDraft(location.key));
  /** The tool chosen (null: the first question is still open). */
  const [tool, setTool] = useState<ChatTool | null>(() =>
    reviewKept !== null ? "review" : initialTool(saved, location.state),
  );
  /** A draft that opened this entry without a tool: the first question starts from it. */
  const [handed] = useState<HomeDraft | null>(() => {
    const restore = (location.state as HomeRestore | null)?.restore;
    return saved === null && reviewKept === null && tool === null ? (restore ?? null) : null;
  });
  /** What the next tool starts from (改 on 要做什麼, 把它當範本, or what was handed over). */
  const [carry, setCarry] = useState<HomeDraft | null>(() => {
    const from = saved ?? handed;
    return from?.choice ? { ...emptyHomeDraft(), ...carriedArticle(from) } : null;
  });
  const [text, setText] = useState(saved?.text ?? handed?.text ?? "");
  /** 改大題 is open. */
  const [changing, setChanging] = useState(false);
  /** The attached exam paper, said above the first question. */
  const paper = carry?.choice?.picked?.exam_paper ? carry.choice.picked : null;

  // The window sits at the bottom of the page (#335), so whenever the teacher comes to a question she
  // asked for, it is brought into view:
  // - Arriving with a tool named (＋新增備課, 回上一步): she asked for that question, so it also takes
  //   the focus, although the page's first render never steals focus otherwise.
  // - Coming back to an entry she left mid-conversation (Back, a reload; its draft was kept with a tool
  //   chosen): the question is scrolled to, and the focus stays where the browser put it.
  // The app shell scrolls every new page to its top in an effect that runs after this one, so the
  // scroll waits for the next frame.
  useEffect(() => {
    const state = location.state as HomeRestore | null;
    const fresh = saved === null && reviewKept === null;
    const asked = fresh && state !== null && (Boolean(state.restore) || isChatTool(state.startTool));
    const resumed = !fresh && (reviewKept !== null || Boolean(saved?.clicked?.tool));
    if (!asked && !resumed) return undefined;
    const el = panelRef.current?.querySelector<HTMLHeadingElement>("h2");
    if (!el) return undefined;
    if (asked) el.focus({ preventScroll: true });
    const frame = requestAnimationFrame(() => scrollToEl(el, "center"));
    return () => cancelAnimationFrame(frame);
  }, [location.state, saved, reviewKept]);

  // While no tool is chosen the entry's draft is kept once it exists; an untouched page leaves nothing.
  useEffect(() => {
    if (tool !== null) return;
    if (!kept.current && text === "" && carry === null) return;
    kept.current = true;
    saveHomeDraft(location.key, { ...emptyHomeDraft(), ...carriedArticle(carry), text, clicked: null });
  }, [location.key, saved, text, carry, tool]);

  // The question that is now current is read out and brought into view. The page's first render never
  // steals focus: the home page opens with nothing chosen.
  const seen = useRef<ChatTool | null | undefined>(undefined);
  useEffect(() => {
    const previous = seen.current;
    seen.current = tool;
    if (previous === undefined || previous === tool) return;
    // With a tool the current question is GuidedStart's card heading; without one it is ours.
    const el = tool === null ? headingRef.current : panelRef.current?.querySelector<HTMLHeadingElement>("h2");
    if (!el) return;
    el.focus({ preventScroll: true });
    scrollToEl(el, "center");
  }, [tool]);

  /** A tile pressed: that tool's questions start here, with the words she typed and the article kept. */
  function choose(next: ChatTool) {
    setCarry({ ...emptyHomeDraft(), ...carriedArticle(carry), text });
    setTool(next);
  }

  /** 改 on 要做什麼: back to the first question, with her words and her article kept for the next tool. */
  function leave(draft: HomeDraft) {
    const kept: HomeDraft = { ...emptyHomeDraft(), ...carriedArticle(draft), text: draft.text };
    setCarry(kept);
    setText(draft.text);
    setTool(null);
    // The effect above keeps this draft for the entry, so Back does not reopen the tool she left.
  }

  /** 把它當範本: another tool in the same window, with this draft carried along. */
  function switchTool(next: HomeTool, draft: HomeDraft) {
    setCarry(draft);
    setTool(next);
  }

  return (
    <div className="home-chat" ref={panelRef}>
      {tool === null ? (
        <section className="start-card" aria-labelledby={`${ids}-question`}>
          {paper && (
            <div className="start-paper">
              <p>
                已選：<strong>{materialTitle(paper)}</strong>｜
                <strong>
                  {rangeValue(carry?.selection ?? null, carry?.selectionLabel, paper.paragraph_count)}
                </strong>
              </p>
              <div className="start-paper-actions">
                <button type="button" className="secondary-button" aria-haspopup="dialog" onClick={() => setChanging(true)}>
                  {SECTION_CHANGE}
                </button>
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => {
                    setCarry(null);
                    headingRef.current?.focus();
                  }}
                >
                  {SECTION_DROP}
                </button>
              </div>
            </div>
          )}
          <h2 id={`${ids}-question`} ref={headingRef} tabIndex={-1}>
            {HOME_Q}
          </h2>
          <PrepCards onChoose={choose} />
        </section>
      ) : tool === "review" ? (
        <ReviewStart key="review" units={units.data} restore={carry} onLeave={leave} />
      ) : (
        <GuidedStart
          key={tool}
          tool={tool}
          units={units.data}
          restore={carry}
          fromState={saved === null}
          onLeave={leave}
          onSwitch={switchTool}
        />
      )}
      {changing && paper && (
        <ExamSectionDialog
          materialId={paper.id}
          title={materialTitle(paper)}
          onClose={() => setChanging(false)}
          onChoose={(range) => {
            setCarry((now) =>
              now ? { ...now, selection: range?.ids ?? null, selectionLabel: range?.label ?? null, longOk: paper.id } : now,
            );
            setChanging(false);
          }}
        />
      )}
    </div>
  );
}
