import { useEffect, useId, useRef, useState } from "react";
import type { ProcessCandidate } from "../../api/types";
import { groupProcess, isDesign, type ProcessGroup } from "./process";
import { SharedRecords } from "./SharedRecords";

/** 「隨這份學習單分享 N 筆紀錄。」, in the share dialog and under the picker. */
export const processLine = (count: number) =>
  count > 0 ? `隨這份學習單分享 ${count} 筆紀錄。` : "目前只分享學習單。";

/**
 * The second step of the share dialog: which of her own records go along with the worksheet, and
 * beside it what the teacher who adopts it will read. Nothing is sent from here.
 */
export function ProcessPicker({
  items,
  ticked,
  onTicked,
  onDone,
}: {
  items: readonly ProcessCandidate[];
  ticked: ReadonlySet<string>;
  onTicked: (refs: ReadonlySet<string>) => void;
  onDone: () => void;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  const previewId = useId();
  useEffect(() => heading.current?.focus(), []);

  const chosen = items.filter((i) => ticked.has(i.ref));
  const design = items.filter(isDesign);
  const classroom = items.filter((i) => !isDesign(i));

  function tick(which: readonly ProcessCandidate[], on: boolean) {
    const next = new Set(ticked);
    for (const { ref } of which) {
      if (on) next.add(ref);
      else next.delete(ref);
    }
    onTicked(next);
  }

  return (
    <div className="com-process">
      <h3 ref={heading} tabIndex={-1}>
        選擇要分享的歷程
      </h3>
      <div className="button-row">
        {design.length > 0 && (
          <button type="button" className="secondary-button small-button" onClick={() => tick(design, true)}>
            全選教學設計歷程
          </button>
        )}
        <button type="button" className="secondary-button small-button" onClick={() => onTicked(new Set())}>
          只分享學習單
        </button>
      </div>
      <div className="com-process-cols">
        <div className="com-process-choices">
          {design.length > 0 && (
            <fieldset className="com-fieldset">
              <legend>教學設計歷程</legend>
              {groupProcess(design).map((g) => (
                <Group key={g.key} group={g} ticked={ticked} onTick={tick} />
              ))}
            </fieldset>
          )}
          {classroom.length > 0 && (
            <fieldset className="com-fieldset">
              <legend>課堂與反思紀錄</legend>
              <div role="status">
                {classroom.some((i) => ticked.has(i.ref)) && (
                  <p className="com-privacy">請確認勾選的紀錄裡沒有學生的名字。</p>
                )}
              </div>
              {groupProcess(classroom).map((g) => (
                <Group key={g.key} group={g} ticked={ticked} onTick={tick} />
              ))}
            </fieldset>
          )}
        </div>
        <section className="com-process-preview" aria-labelledby={previewId}>
          <h4 id={previewId}>接手教師會看到</h4>
          {chosen.length > 0 ? <SharedRecords items={chosen} headings /> : <p className="field-hint">只有學習單。</p>}
        </section>
      </div>
      <div className="com-process-foot">
        <p role="status">{processLine(chosen.length)}</p>
        <button type="button" className="primary-button" onClick={onDone}>
          完成
        </button>
      </div>
    </div>
  );
}

function Group({
  group,
  ticked,
  onTick,
}: {
  group: ProcessGroup<ProcessCandidate>;
  ticked: ReadonlySet<string>;
  onTick: (items: readonly ProcessCandidate[], on: boolean) => void;
}) {
  const count = group.items.filter((i) => ticked.has(i.ref)).length;
  const all = count === group.items.length;
  return (
    <details className="com-process-group">
      <summary>
        {group.name}{" "}
        <span className="com-process-count">
          {count} / {group.items.length}
        </span>
      </summary>
      <label className="check-row">
        <input
          type="checkbox"
          checked={all}
          ref={(el) => {
            if (el) el.indeterminate = count > 0 && !all;
          }}
          onChange={(e) => onTick(group.items, e.target.checked)}
        />
        <span>
          全選這一組<span className="sr-only">：{group.name}</span>
        </span>
      </label>
      <ul>
        {group.items.map((item) => (
          <Item key={item.ref} item={item} ticked={ticked.has(item.ref)} onTick={(on) => onTick([item], on)} />
        ))}
      </ul>
    </details>
  );
}

/** How much of a record shows before 「看全文」. */
const SHORT_LINES = 4;
const SHORT_CHARS = 120;

function Item({ item, ticked, onTick }: { item: ProcessCandidate; ticked: boolean; onTick: (on: boolean) => void }) {
  const textId = useId();
  const [whole, setWhole] = useState(false);
  const text = item.parts.map((p) => (p.heading ? `${p.heading}\n${p.text}` : p.text)).join("\n\n").trim();
  const start = Array.from(text.split("\n").slice(0, SHORT_LINES).join("\n")).slice(0, SHORT_CHARS).join("").trimEnd();
  const long = start.length < text.length;
  return (
    <li>
      <label className="check-row">
        <input type="checkbox" checked={ticked} aria-describedby={textId} onChange={(e) => onTick(e.target.checked)} />
        <span>{item.label}</span>
      </label>
      <div className="com-process-text">
        <p id={textId} className="com-text">
          {long && !whole ? `${start}…` : text}
        </p>
        {long && (
          <button type="button" className="text-link is-plain" aria-expanded={whole} onClick={() => setWhole(!whole)}>
            {whole ? "收起全文" : "看全文"}
            <span className="sr-only">：{item.label}</span>
          </button>
        )}
      </div>
    </li>
  );
}
