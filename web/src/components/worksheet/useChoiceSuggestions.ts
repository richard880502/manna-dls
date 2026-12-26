// Drafted with meta-models/Muse-Glimmer-1.5-30B for #691. The worksheet uses the configured AI provider.
import { useEffect, useRef, useState } from "react";
import type { WsItem } from "../../api/types";
import { api } from "../../api/client";

function freeIndices(item: WsItem): number[] {
  return [0, 1, 2, 3].filter((i) => {
    const opt = item.options?.[i];
    return opt == null || opt.trim() === "" || item.suggested_option_indices?.includes(i);
  });
}
function sameQuestion(a: WsItem, b: WsItem): boolean {
  if (
    a.id !== b.id ||
    a.prompt !== b.prompt ||
    a.answer_format !== b.answer_format ||
    a.answer !== b.answer ||
    a.evidence !== b.evidence ||
    a.options.length !== b.options.length ||
    a.options.some((v, i) => v !== b.options[i])
  )
    return false;
  const x = a.suggested_option_indices ?? [],
    y = b.suggested_option_indices ?? [];
  return x.length === y.length && x.every((v, i) => v === y[i]);
}
export function useChoiceSuggestions(
  worksheetId: number,
  flush: () => Promise<string | null>,
  blockId: string,
  item: WsItem,
  changeItem: (change: (it: WsItem) => WsItem) => void,
  enabled: boolean,
) {
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const mountedRef = useRef(true);
  const requestRef = useRef(0);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      requestRef.current += 1;
    };
  }, []);

  const eligible = (it: WsItem): boolean =>
    enabled &&
    typeof it.prompt === "string" &&
    it.prompt.trim().length > 0 &&
    it.answer_format === "選擇題" &&
    Array.isArray(it.options) &&
    it.options.length <= 4 &&
    freeIndices(it).length > 0;

  const canSuggest: boolean = eligible(item);

  const cancel = (): void => {
    requestRef.current++;
    setBusy(false);
    setMessage("");
  };
  async function suggest(next: WsItem) {
    if (!eligible(next)) return;
    const requestId = ++requestRef.current;
    const isCurrent = () => mountedRef.current && requestRef.current === requestId;

    setBusy(true);
    setMessage("正在產生選擇題建議…");

    try {
      const flushError = await flush();
      if (!isCurrent()) return;
      if (flushError) {
        setBusy(false);
        setMessage(flushError);
        return;
      }

      const result = await api.suggestWorksheetChoices(worksheetId, blockId, next.id, next.prompt);
      if (!isCurrent()) return;

      const free = freeIndices(next);
      if (
        result.options.length !== 4 ||
        !result.options.includes(result.answer) ||
        [0, 1, 2, 3].some((i) => !free.includes(i) && result.options[i] !== next.options[i])
      ) {
        setMessage("建議不符合題目，已保留原本的選項。");
        return;
      }

      let applied = false;
      changeItem((it) => {
        if (!sameQuestion(it, next)) return it;
        applied = true;
        return {
          ...it,
          options: result.options,
          answer: result.answer,
          suggested_option_indices: freeIndices(next),
        };
      });
      setMessage(applied ? "請在教師版確認正解。" : "已保留你剛才的修改。");
    } catch {
      if (isCurrent()) setMessage("無法建議選項，請稍後再試。");
    } finally {
      if (isCurrent()) setBusy(false);
    }
  }
  return { busy, message, suggest, cancel, canSuggest };
}
