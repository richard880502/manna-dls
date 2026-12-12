import { OBJECTIVE_KIND_LABEL } from "../../lib/objectives";
import { useId } from "react";
import type { ExitKind } from "../../api/types";
import {
  EXIT_KIND_LABEL,
  INFO_FUNCTION_LABEL,
  briefIsEmpty,
  emptyBrief,
} from "../../lib/worksheet";
import { isFromFields } from "../../lib/objectives";
import type { WorksheetController } from "./useWorksheet";

/**
 * 從課例帶入的內容 (the settings form, #396): the objectives, words and tasks a worksheet made from a
 * lesson brought along, each editable or removable before generating. Nothing when it brought none.
 */
export function CarriedFromLesson({ ws, locked }: { ws: WorksheetController; locked: boolean }) {
  const ids = useId();
  const state = ws.state;
  if (!state) return null;
  const { brief, content } = state;
  // The objectives of the two fields are edited above; the lesson's (and the teacher's own on the sheet) here.
  const carried = content.objectives.filter((o) => !isFromFields(o));
  const hasCarried = carried.length > 0 || !briefIsEmpty(brief);
  return (
    <>
      {hasCarried && (
        <section className="ws-carried" aria-labelledby={`${ids}-carried`}>
          <div className="head-row">
            <h2 id={`${ids}-carried`}>從課例帶入的內容</h2>
            <button
              type="button"
              className="text-link is-plain"
              disabled={locked}
              onClick={() => {
                ws.setBrief(() => emptyBrief());
                ws.setContent((c) => ({ ...c, objectives: c.objectives.filter(isFromFields) }));
              }}
            >
              全部不帶入
            </button>
          </div>
          <p className="quiet-note">這些只是起點。可以改、可以拿掉；在這裡改不會動到課例。</p>

          {carried.length > 0 && (
            <div role="group" aria-label="帶入的學習目標">
              <p className="ws-sub">學習目標</p>
              <ul className="ws-carried-list">
                {carried.map((o, i) => (
                  <li key={o.id}>
                    <span className="soft-tag">{OBJECTIVE_KIND_LABEL[o.type]}</span>
                    <input
                      type="text"
                      lang="en"
                      aria-label={`學習目標 ${i + 1}`}
                      value={o.student_facing_en}
                      placeholder={o.text || "I can …"}
                      disabled={locked}
                      onChange={(e) =>
                        ws.setContent((c) => ({
                          ...c,
                          objectives: c.objectives.map((x) =>
                            x.id === o.id ? { ...x, student_facing_en: e.target.value } : x,
                          ),
                        }))
                      }
                    />
                    <button
                      type="button"
                      className="text-link is-plain"
                      aria-label={`拿掉學習目標 ${i + 1}`}
                      disabled={locked}
                      onClick={() =>
                        ws.setContent((c) => ({ ...c, objectives: c.objectives.filter((x) => x.id !== o.id) }))
                      }
                    >
                      拿掉
                    </button>
                    {o.text && <p className="quiet-note">{o.text}</p>}
                  </li>
                ))}
              </ul>
            </div>
          )}

          {brief.tasks.length > 0 && (
            <div role="group" aria-label="帶入的問題與任務">
              <p className="ws-sub">問題與任務</p>
              <ul className="ws-carried-list">
                {brief.tasks.map((t, i) => (
                  <li key={t.id}>
                    {t.function && <span className="soft-tag">{INFO_FUNCTION_LABEL[t.function]}</span>}
                    <input
                      type="text"
                      aria-label={`帶入的任務 ${i + 1}`}
                      value={t.text}
                      disabled={locked}
                      onChange={(e) =>
                        ws.setBrief((b) => ({
                          ...b,
                          tasks: b.tasks.map((x) => (x.id === t.id ? { ...x, text: e.target.value } : x)),
                        }))
                      }
                    />
                    <button
                      type="button"
                      className="text-link is-plain"
                      aria-label={`拿掉任務 ${i + 1}`}
                      disabled={locked}
                      onClick={() => ws.setBrief((b) => ({ ...b, tasks: b.tasks.filter((x) => x.id !== t.id) }))}
                    >
                      拿掉
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          )}

          <TextList
            title="暖身想法"
            itemName="暖身想法"
            values={brief.warmup}
            locked={locked}
            onChange={(warmup) => ws.setBrief((b) => ({ ...b, warmup }))}
          />
          <TextList
            title="關鍵字彙"
            itemName="關鍵字"
            values={brief.vocabulary}
            locked={locked}
            lang="en"
            onChange={(vocabulary) => ws.setBrief((b) => ({ ...b, vocabulary }))}
          />
          {brief.exit_ticket.length > 0 && (
            <div role="group" aria-label="帶入的 Exit ticket">
              <p className="ws-sub">Exit ticket</p>
              <ul className="ws-carried-list">
                {brief.exit_ticket.map((e, i) => (
                  // oxlint-disable-next-line react/no-array-index-key -- plain strings, edited in place
                  <li key={i}>
                    <span className="soft-tag">{EXIT_KIND_LABEL[e.kind as ExitKind]}</span>
                    <input
                      type="text"
                      aria-label={`帶入的 Exit ticket ${i + 1}`}
                      value={e.text}
                      disabled={locked}
                      onChange={(ev) =>
                        ws.setBrief((b) => ({
                          ...b,
                          exit_ticket: b.exit_ticket.map((x, j) => (j === i ? { ...x, text: ev.target.value } : x)),
                        }))
                      }
                    />
                    <button
                      type="button"
                      className="text-link is-plain"
                      aria-label={`拿掉 Exit ticket ${i + 1}`}
                      disabled={locked}
                      onClick={() =>
                        ws.setBrief((b) => ({ ...b, exit_ticket: b.exit_ticket.filter((_, j) => j !== i) }))
                      }
                    >
                      拿掉
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </section>
      )}
    </>
  );
}

function TextList({
  title,
  itemName,
  values,
  locked,
  lang,
  onChange,
}: {
  title: string;
  itemName: string;
  values: string[];
  locked: boolean;
  lang?: string;
  onChange: (next: string[]) => void;
}) {
  if (values.length === 0) return null;
  return (
    <div role="group" aria-label={`帶入的${title}`}>
      <p className="ws-sub">{title}</p>
      <ul className="ws-carried-list">
        {values.map((value, i) => (
          // oxlint-disable-next-line react/no-array-index-key -- plain strings, edited in place
          <li key={i}>
            <input
              type="text"
              lang={lang}
              aria-label={`帶入的${itemName} ${i + 1}`}
              value={value}
              disabled={locked}
              onChange={(e) => onChange(values.map((v, j) => (j === i ? e.target.value : v)))}
            />
            <button
              type="button"
              className="text-link is-plain"
              aria-label={`拿掉${itemName} ${i + 1}`}
              disabled={locked}
              onClick={() => onChange(values.filter((_, j) => j !== i))}
            >
              拿掉
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
