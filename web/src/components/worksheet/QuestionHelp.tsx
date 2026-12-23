import type { WsItem, WsLevel } from "../../api/types";
import type { SheetSelection } from "../../lib/blockRevise";
import { frameShown, hintLabel, hintLevel } from "../../lib/worksheet";
import { OptionalRow } from "./OptionalRow";

const FRAME_PLACEHOLDER = "例：Hello, everyone. My answer is ___ because ___. Thank you.";
const HINT_PLACEHOLDER = "給需要的學生的英文提示：去哪裡找、注意什麼";

type Field = "hint" | "frame";

const SUGGESTION = {
  hint: { key: "suggested_start", name: "怎麼開始" },
  frame: { key: "suggested_share", name: "怎麼分享" },
} as const;

/**
 * The question's own hint and sentence frame. On a 差異化學習單 they are the 一般版's 怎麼開始 and
 * 怎麼分享 (#632): both print as they are, and Manna's suggestion for an empty one waits for the
 * teacher to take it or not.
 */
export function QuestionHelp({
  item,
  no,
  blockId,
  level,
  levels,
  differentiated,
  disabled,
  onChange,
  setDraft,
}: {
  item: WsItem;
  no: number;
  blockId: string;
  level: WsLevel;
  levels: WsLevel[];
  differentiated: boolean;
  disabled: boolean;
  onChange: (change: (it: WsItem) => WsItem) => void;
  setDraft: (selection: SheetSelection) => void;
}) {
  const hint = item.hint ?? "";
  const frame = item.frame ?? "";
  // The hint prints in the lowest of the worksheet's versions (基礎版 when there is one). An
  // empty one is offered where 基礎版 is; a written one shows wherever it is, saying where it
  // prints (or that it cannot).
  const hintPrints = item.levels.includes(hintLevel(levels));
  // The sentence frame is offered under every question where it prints (every question is shared
  // aloud, issue #272).
  const framePrints = frameShown(level, levels);
  const rowProps = (field: Field) => ({
    no,
    disabled,
    polish: { field: "item_support", kind: field, block_id: blockId, item_id: item.id } as const,
    note: { block_id: blockId, field: "item", item_id: item.id, offsets: false, onNote: setDraft } as const,
    onChange: (text: string) => onChange((it) => ({ ...it, [field]: text })),
  });

  const suggestion = (field: Field) => {
    const { key, name } = SUGGESTION[field];
    const text = item[key]?.trim();
    if (level !== "standard" || !text || (item[field] ?? "").trim() !== "") return null;
    const decide = (take: boolean) =>
      onChange((it) => {
        const { [key]: _gone, ...rest } = it;
        return take ? { ...rest, [field]: text } : rest;
      });
    return (
      <p className="ws-suggest" lang="zh-Hant">
        <span>
          AI 建議・{name}：<span lang="en">{text}</span>
        </span>
        <button
          type="button"
          className="text-link is-plain"
          aria-label={`加入${name}建議 ${no}`}
          disabled={disabled}
          onClick={() => decide(true)}
        >
          加入
        </button>
        <button
          type="button"
          className="text-link is-plain"
          aria-label={`不用${name}建議 ${no}`}
          disabled={disabled}
          onClick={() => decide(false)}
        >
          不用
        </button>
      </p>
    );
  };

  return (
    <>
      {suggestion("hint")}
      {differentiated ? (
        <OptionalRow {...rowProps("hint")} title="怎麼開始" value={hint} placeholder={HINT_PLACEHOLDER} offer removable />
      ) : (
        ((hintPrints && levels.includes("basic")) || hint.trim() !== "") && (
          <OptionalRow
            {...rowProps("hint")}
            title={hintLabel(levels, item.levels)}
            value={hint}
            placeholder={HINT_PLACEHOLDER}
            always
          />
        )
      )}
      {suggestion("frame")}
      <OptionalRow
        {...rowProps("frame")}
        className="ws-frame"
        title={differentiated ? "怎麼分享" : framePrints ? "句型框架" : "句型框架（這個版本不印）"}
        name={differentiated ? "怎麼分享" : "句型框架"}
        value={frame}
        placeholder={FRAME_PLACEHOLDER}
        offer={differentiated || framePrints}
        removable
      />
    </>
  );
}
