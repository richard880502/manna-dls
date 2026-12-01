import type { WsLevel, WsScaffold } from "../../api/types";
import { SCAFFOLD_TYPE_LABEL, STEPS_LEAD } from "../../lib/worksheet";
import { SheetText } from "./SheetText";
import { WordBankEditor } from "./WordBankEditor";
import type { WorksheetController } from "./useWorksheet";
import type { BlockPatch } from "./blockPatch";
import { LevelChips } from "./LevelChips";
import { PrintedAs } from "./PrintedAs";

export function ScaffoldEditor({
  scaffold: s, ws, name, levels, locked, edits: { patch, patchScaffold }, printedAs,
}: {
  scaffold: WsScaffold;
  ws: WorksheetController;
  name: string;
  levels: WsLevel[];
  locked: boolean;
  edits: BlockPatch;
  printedAs: (text: string) => string | null;
}) {
  if (s.type === "procedural") {
    return (
      <div className="ws-procedure" role="group" aria-label={`程序鷹架 ${name}`}>
        <p className="ws-support-head" lang="zh-Hant">
          <span className={s.auto ? "ws-auto" : ""}>
            {SCAFFOLD_TYPE_LABEL.procedural}
            {s.auto ? "（自動產生）" : ""}
          </span>
          <LevelChips
            name="這個鷹架"
            all={levels}
            value={s.levels}
            disabled={locked}
            onChange={(next) => patchScaffold(s.id, (x) => ({ ...x, levels: next }))}
          />
          <button
            type="button"
            className="text-link is-plain"
            disabled={locked}
            aria-label="刪除程序鷹架"
            onClick={() => patch((b) => ({ ...b, scaffolds: b.scaffolds.filter((x) => x.id !== s.id) }))}
          >
            刪除
          </button>
        </p>
        {!s.heading?.trim() && <p className="ws-steps-lead">{STEPS_LEAD}</p>}
        <ol>
          {s.steps.map((stepText, i) => (
            // oxlint-disable-next-line react/no-array-index-key -- plain strings, edited in place
            <li key={i}>
              <SheetText
                label={`步驟 ${i + 1}（${name}）`}
                value={stepText}
                disabled={locked}
                onChange={(text) =>
                  patchScaffold(s.id, (x) => ({ ...x, steps: x.steps.map((v, j) => (j === i ? text : v)) }))
                }
              />
              <PrintedAs text={printedAs(stepText)} />
            </li>
          ))}
        </ol>
      </div>
    );
  }
  return (
  <div className="ws-support" role="group" aria-label={`鷹架 ${s.kind}`}>
    <p className="ws-support-head" lang="zh-Hant">
      <span>
        {SCAFFOLD_TYPE_LABEL[s.type]}：{s.kind}
      </span>
      <LevelChips
        name="這個鷹架"
        all={levels}
        value={s.levels}
        disabled={locked}
        onChange={(next) => patchScaffold(s.id, (x) => ({ ...x, levels: next }))}
      />
      <button
        type="button"
        className="text-link is-plain"
        disabled={locked}
        aria-label={`刪除鷹架 ${s.kind}`}
        onClick={() => patch((b) => ({ ...b, scaffolds: b.scaffolds.filter((x) => x.id !== s.id) }))}
      >
        刪除
      </button>
    </p>
    {s.bank ? (
      <WordBankEditor ws={ws} scaffold={s} bank={s.bank} name={name} locked={locked} onChange={(change) => patchScaffold(s.id, change)} />
    ) : (
      <SheetText
        label={`${s.kind}（${name}）`}
        value={s.content}
        disabled={locked}
        onChange={(text) => patchScaffold(s.id, (x) => ({ ...x, content: text }))}
      />
    )}
  </div>
  );
}
