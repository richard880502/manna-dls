import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useLocation } from "react-router";
import { api } from "../../api/client";
import { REQUEST_MAX, type HomeTool } from "../../lib/create";
import {
  emptyHomeDraft,
  loadHomeDraft,
  saveHomeDraft,
  type HomeDraft,
  type HomeRestore,
} from "../../lib/longMaterial";
import { HOME_PLACEHOLDER, HOME_Q, HOME_SEND, REQUEST_LABEL, isHomeTool, startToolOf } from "../../lib/start";
import { scrollToEl } from "../../lib/scroll";
import { useAutoGrow } from "../../lib/useAutoGrow";
import { useLoad } from "../../lib/useLoad";
import { PrepCards } from "../home/PrepCards";
import { GuidedStart } from "./GuidedStart";

/**
 * Which tool the window opens with, read once: the draft saved for this history entry, else the
 * router state (回上一步's draft, or a tile that was named), else nothing chosen.
 */
function initialTool(locationKey: string, state: unknown): HomeTool | null {
  const savedTool = loadHomeDraft(locationKey)?.clicked?.tool;
  if (savedTool !== undefined && isHomeTool(savedTool)) return savedTool;
  const restore = (state as HomeRestore | null)?.restore;
  if (restore) return startToolOf(restore);
  const startTool = (state as HomeRestore | null)?.startTool;
  return isHomeTool(startTool) ? startTool : null;
}

/**
 * The home page's chat window (issue #321): 「今天想準備什麼？」 and the questions that follow, one
 * conversation in one panel. Manna asks, the teacher answers by pressing an option, her answer stays
 * in the conversation as her own bubble, and the composer sits at the bottom the whole time. Only
 * when generation starts does the page change.
 */
export function HomeChat() {
  const ids = useId();
  const location = useLocation();
  const units = useLoad(api.listUnits);
  const panelRef = useRef<HTMLDivElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const boxRef = useRef<HTMLTextAreaElement>(null);
  /** The tool chosen (null: the first question is still open). */
  const [tool, setTool] = useState<HomeTool | null>(() => initialTool(location.key, location.state));
  /** What the next tool starts from (改 on 要做什麼, or 把它當範本). */
  const [carry, setCarry] = useState<HomeDraft | null>(null);
  const [text, setText] = useState("");
  useAutoGrow(boxRef, text);

  // Arriving with a tool named (＋新增備課, 回上一步): the teacher asked for that question, so it is
  // brought into view even though the page's first render never steals focus.
  useEffect(() => {
    const state = location.state as HomeRestore | null;
    if (!state) return;
    if (!state.restore && !isHomeTool(state.startTool)) return;
    const el = panelRef.current?.querySelector<HTMLHeadingElement>("h2");
    if (!el) return;
    el.focus({ preventScroll: true });
    scrollToEl(el, "center");
  }, [location.state]);

  // The question that is now current is read out and brought into view. The page's first render never
  // steals focus: the home page opens with nothing chosen.
  const seen = useRef<HomeTool | null | undefined>(undefined);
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

  /** A tile pressed: that tool's questions start here, with the words in the composer and the article kept. */
  function choose(next: HomeTool) {
    setCarry({ ...emptyHomeDraft(), text, choice: carry?.choice ?? null });
    setTool(next);
  }

  /** 改 on 要做什麼: back to the first question, with her words and her article kept for the next tool. */
  function leave(draft: HomeDraft) {
    const kept: HomeDraft = { ...emptyHomeDraft(), text: draft.text, choice: draft.choice };
    setCarry(kept);
    setText(draft.text);
    setTool(null);
    // Back must not reopen the tool she left.
    saveHomeDraft(location.key, { ...kept, clicked: null });
  }

  /** 把它當範本: another tool in the same window, with this draft carried along. */
  function switchTool(next: HomeTool, draft: HomeDraft) {
    setCarry(draft);
    setTool(next);
  }

  /** The typed words are 「Manna 幫我設計」's request; nothing typed sends nothing. */
  function send() {
    const words = text.trim();
    if (!words) return;
    setCarry({ ...emptyHomeDraft(), text: words, choice: carry?.choice ?? null });
    setTool("worksheet");
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing || event.keyCode === 229) return;
    event.preventDefault();
    send();
  }

  return (
    <div className="home-chat" ref={panelRef}>
      {tool === null ? (
        <>
          <section className="start-card" aria-labelledby={`${ids}-question`}>
            <h2 id={`${ids}-question`} ref={headingRef} tabIndex={-1}>
              {HOME_Q}
            </h2>
            <PrepCards onChoose={choose} />
          </section>
          <div className="home-chat-composer">
            <label className="sr-only" htmlFor={`${ids}-box`}>
              {REQUEST_LABEL}
            </label>
            <textarea
              id={`${ids}-box`}
              ref={boxRef}
              className="start-request"
              rows={2}
              maxLength={REQUEST_MAX}
              value={text}
              placeholder={HOME_PLACEHOLDER}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={onKeyDown}
            />
            <button type="button" className="home-chat-send" aria-label={HOME_SEND} onClick={send}>
              <span aria-hidden="true">↑</span>
            </button>
          </div>
        </>
      ) : (
        <GuidedStart
          key={tool}
          tool={tool}
          units={units.data}
          restore={carry}
          onLeave={leave}
          onSwitch={switchTool}
        />
      )}
    </div>
  );
}
