import { QUESTION_IDS, type CoreDraftRequest, type CoreRevision, type QuestionId, type RevisionLink } from "../api/types";
import { buildDraft, focusFromServer, type FocusState } from "./core";

export const REVISION_HINT = "教完後 3–7 天是修訂的好時機；想早一點或晚一點都可以。";

export const HEADLINE_MAX = 80;

/** The revision's focuses as editor state, in order. */
export function revisionFocuses(revision: CoreRevision): FocusState[] {
  return [...(revision.version?.focuses ?? [])].sort((a, b) => a.position - b.position).map(focusFromServer);
}

export const linkKey = (focusId: number, q: QuestionId, eventId: number) => `${focusId}:${q}:${eventId}`;

export function linkSet(links: RevisionLink[]): Set<string> {
  return new Set(links.map((l) => linkKey(l.focus_id, l.question_id, l.record_event_id)));
}

/** Ticks as the API takes them: the complete set, everything not listed is un-ticked. */
export function linksFromSet(ticked: Set<string>): RevisionLink[] {
  return [...ticked].map((key) => {
    const [focus, question, event] = key.split(":");
    return { focus_id: Number(focus), question_id: question as QuestionId, record_event_id: Number(event) };
  });
}

export function buildRevisionDraft(focuses: FocusState[], ticked: Set<string>): CoreDraftRequest & { links: RevisionLink[] } {
  return { ...buildDraft(focuses), links: linksFromSet(ticked) };
}

export { QUESTION_IDS };
