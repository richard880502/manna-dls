import { shareCountNote } from "../../lib/worksheet";

/** Under a frame for sharing aloud, when the question asks for another number than it has room for. */
export function ShareCountNote({ prompt, frame }: { prompt: string; frame: string }) {
  const note = shareCountNote(prompt, frame);
  return note ? (
    <p className="ws-step-review" role="status" lang="zh-Hant">
      {note}
    </p>
  ) : null;
}
