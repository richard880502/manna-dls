import { useState } from "react";
import type { WsItemTier, WsLevel } from "../../api/types";
import { OptionalRow } from "./OptionalRow";
import { ShareCountNote } from "./ShareCountNote";
import { TierEditor, type SupportMemory } from "./TierEditor";

/**
 * Under a question in a 基礎版 or 進階版 made by 差異化學習單: 怎麼開始 and 怎麼分享, in the order they
 * print. 克漏字 and 字庫 are never Manna's: the teacher adds them here.
 */
export function VersionHelp({
  itemId,
  prompt,
  tier,
  no,
  level,
  disabled,
  memory,
  onChange,
}: {
  itemId: string;
  /** The question as this version prints it. */
  prompt: string;
  tier: WsItemTier;
  no: number;
  level: WsLevel;
  disabled: boolean;
  memory: SupportMemory;
  onChange: (change: (t: WsItemTier) => WsItemTier) => void;
}) {
  const [adding, setAdding] = useState(false);
  const support = adding || tier.support_kind !== "none";
  return (
    <>
      <OptionalRow
        title="怎麼開始"
        no={no}
        value={(tier.start ?? []).join("\n")}
        placeholder="引導學生思考的英文小問題，一行一個"
        disabled={disabled}
        offer
        removable
        onChange={(text) =>
          onChange((t) => ({ ...t, start: text === "" ? [] : text.split("\n").map((l) => l.trimStart()) }))
        }
      />
      {support && (
        <TierEditor
          itemId={itemId}
          tier={tier}
          no={no}
          level={level}
          teacher={false}
          disabled={disabled}
          memory={memory}
          onChange={onChange}
          noneNote="不加：這個版本只印上面的怎麼開始和下面的怎麼分享。"
        />
      )}
      <OptionalRow
        title="怎麼分享"
        className="ws-frame"
        no={no}
        value={tier.share ?? ""}
        placeholder="分享句型：開場、用 ___ 留空的句子、感謝詞"
        disabled={disabled}
        offer
        removable
        onChange={(share) => onChange((t) => ({ ...t, share }))}
      />
      <ShareCountNote prompt={prompt} frame={tier.share ?? ""} />
      {!support && (
        <p className="ws-add-frame-row">
          <button
            type="button"
            className="text-link is-plain ws-add-frame"
            lang="zh-Hant"
            aria-label={`加克漏字或字庫 ${no}`}
            disabled={disabled}
            onClick={() => setAdding(true)}
          >
            ＋ 加克漏字或字庫
          </button>
        </p>
      )}
    </>
  );
}
