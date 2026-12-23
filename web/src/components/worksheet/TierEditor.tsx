import { useState } from "react";
import type { WsItemTier, WsLevel, WsSupportKind } from "../../api/types";
import { LEVEL_LABEL, SUPPORT_KIND_LABEL, buildSupport } from "../../lib/worksheet";
import { SheetText } from "./SheetText";

/** Lines typed one per line (blank lines dropped on save by the server's trim). */
const linesOf = (text: string) => text.split("\n").map((l) => l.trimStart());
/** A word bank typed with commas (or 、). */
const wordsOf = (text: string) => text.split(/[,、]/).map((w) => w.trimStart());

/** What a version's support looked like in each form it had this session, so choosing a form
 * again brings back its lines instead of making them anew (the word bank and model sentence are the
 * version's, whatever the form). Keyed `item|level|kind`. */
export type SupportMemory = Map<string, string[]>;

/** Every version may use every form (#632: the teacher chooses; Manna writes none). */
const KINDS: readonly WsSupportKind[] = ["cloze", "word_bank", "sentence_frame", "sentence_starter", "none"];

const SUPPORT_PLACEHOLDER: Record<WsSupportKind, string> = {
  cloze: "克漏字：英文句子，挖空 1–3 個關鍵字（___）",
  word_bank: "字庫的英文使用說明（可不寫）",
  sentence_frame: "句型框架：用 ___ 留空的英文句子",
  sentence_starter: "句首：英文句子的開頭",
  none: "",
};

/** The forms that print a word bank (a starter does not, T3). */
const PRINTS_BANK = new Set<WsSupportKind>(["cloze", "word_bank", "sentence_frame"]);

/**
 * 差異化學習單: one question's part for the version shown — its support form, the lines printed
 * under the question, the word bank and the model sentence they are made from; in the teacher
 * view also this version's answer and scoring note. Choosing another form makes its support from
 * the model sentence and word bank ([`buildSupport`]); the lines stay editable.
 */
export function TierEditor({
  itemId,
  tier,
  no,
  level,
  teacher,
  disabled,
  memory,
  onChange,
  noneNote = "不給支持：這個版本在題目下方只印作答處。",
}: {
  itemId: string;
  tier: WsItemTier;
  no: number;
  level: WsLevel;
  teacher: boolean;
  disabled: boolean;
  memory: SupportMemory;
  onChange: (change: (t: WsItemTier) => WsItemTier) => void;
  /** What 不給支持 leaves under the question. */
  noneNote?: string;
}) {
  const name = LEVEL_LABEL[level];
  const kind = tier.support_kind;
  /** Why the support of the form just chosen could not be made (shown for that version and form). */
  const [unmade, setUnmade] = useState<{ level: WsLevel; kind: WsSupportKind; missing: "model_sentence" | "words" } | null>(
    null,
  );
  const key = (k: WsSupportKind) => `${itemId}|${level}|${k}`;

  /** Makes the support of `next` from the model sentence and bank; says so when it cannot. */
  const make = (next: WsSupportKind) => {
    const built = buildSupport(next, tier.model_sentence, tier.word_bank);
    if (built && !built.ok) {
      setUnmade({ level, kind: next, missing: built.missing });
      onChange((t) => ({ ...t, support_kind: next }));
      return;
    }
    setUnmade(null);
    onChange((t) => (built ? { ...t, support_kind: next, support: built.support, word_bank: built.word_bank } : { ...t, support_kind: next }));
  };
  const choose = (next: WsSupportKind) => {
    memory.set(key(kind), tier.support);
    const before = next === "none" ? undefined : memory.get(key(next));
    if (before) {
      setUnmade(null);
      onChange((t) => ({ ...t, support_kind: next, support: before }));
    } else make(next);
  };
  const note = unmade && unmade.level === level && unmade.kind === kind ? unmade : null;

  return (
    <div className="ws-hint ws-tier" lang="zh-Hant" role="group" aria-label={`${name}的支持 ${no}`}>
      <span>
        {name}的支持
        <select
          aria-label={`支持形式 ${no}`}
          value={kind}
          disabled={disabled}
          onChange={(e) => choose(e.target.value as WsSupportKind)}
        >
          {KINDS.map((k) => (
            <option key={k} value={k}>
              {SUPPORT_KIND_LABEL[k]}
            </option>
          ))}
        </select>
      </span>
      <div className="ws-tier-body">
        {kind === "none" ? (
          <p className="quiet-note">{noneNote}</p>
        ) : (
          <>
            <SheetText
              label={`支持 ${no}（每行一項）`}
              value={tier.support.join("\n")}
              placeholder={SUPPORT_PLACEHOLDER[kind]}
              disabled={disabled}
              onChange={(text) => onChange((t) => ({ ...t, support: linesOf(text) }))}
            />
            {PRINTS_BANK.has(kind) ? (
              <SheetText
                label={`字庫 ${no}（用逗號分開）`}
                value={tier.word_bank.join(", ")}
                placeholder="字庫：英文字詞，用逗號分開"
                disabled={disabled}
                onChange={(text) => onChange((t) => ({ ...t, word_bank: wordsOf(text) }))}
              />
            ) : (
              tier.word_bank.some((w) => w.trim() !== "") && (
                <p className="quiet-note">字庫還留著，句首不印字庫：{tier.word_bank.join(", ")}</p>
              )
            )}
          </>
        )}
        {note && (
          <p className="ws-tier-note" role="status">
            {note.missing === "model_sentence"
              ? `這個版本沒有範句，沒辦法自動做成「${SUPPORT_KIND_LABEL[note.kind]}」；上面的支持照舊，可以直接改。也可以先寫範句，再按「依範句重做」。`
              : "沒有字庫也沒有範句，沒辦法自動做成字庫；請在字庫寫幾個字詞（用逗號分開），或先寫範句再按「依範句重做」。"}
          </p>
        )}
        {kind !== "none" && (
          <div className="ws-tier-model">
            <span>範句（不印出）</span>
            <SheetText
              label={`範句 ${no}（不印出）`}
              value={tier.model_sentence}
              placeholder="完整的英文範句"
              disabled={disabled}
              onChange={(model_sentence) => onChange((t) => ({ ...t, model_sentence }))}
            />
            <button
              type="button"
              className="text-link is-plain"
              aria-label={`依範句重做支持 ${no}`}
              disabled={disabled}
              onClick={() => make(kind)}
            >
              依範句重做
            </button>
          </div>
        )}
      </div>
      {teacher && (
        <div className="ws-answer">
          <div className="ws-answer-row">
            <span>參考答案（{name}）</span>
            <SheetText
              label={`參考答案 ${no}`}
              value={tier.answer}
              disabled={disabled}
              onChange={(answer) => onChange((t) => ({ ...t, answer }))}
            />
          </div>
          <div className="ws-answer-row">
            <span>評分說明（{name}）</span>
            <SheetText
              label={`評分說明 ${no}`}
              lang="zh-Hant"
              value={tier.scoring}
              disabled={disabled}
              onChange={(scoring) => onChange((t) => ({ ...t, scoring }))}
            />
          </div>
        </div>
      )}
    </div>
  );
}
