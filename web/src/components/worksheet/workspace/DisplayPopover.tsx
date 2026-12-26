import { useId } from "react";
import type { WsLevel, WsVocabLang } from "../../../api/types";
import { DISCOVER_OBJECTIVES_NOTE, isDiscover } from "../../../lib/pattern";
import { LEVEL_LABEL, VOCAB_LANGS, VOCAB_LANG_LABEL, vocabLanguage } from "../../../lib/worksheet";
import type { WorksheetController } from "../useWorksheet";
import type { VocabFill } from "./useVocabFill";
import { ToolbarPopover } from "./ToolbarPopover";

/**
 * 顯示: what the sheet shows (學習目標, where the Key Vocabulary tables go, the language of their
 * meanings: one choice, or one per version on a 差異化學習單). The two Key Vocabulary settings say
 * so by name: a block's Word bank (its 字詞表 support) is another thing, which they do not move or
 * translate. A sheet without Key Vocabulary has them off, with a line that says why.
 */
export function DisplayPopover({
  ws,
  fill,
  disabled,
}: {
  ws: WorksheetController;
  fill: VocabFill;
  disabled: boolean;
}) {
  const radio = useId();
  const content = ws.state?.content;
  if (!content) return null;
  const hasTable = content.blocks.some((b) => b.enabled && b.vocabulary.length > 0);
  const tableOff = disabled || !hasTable;
  const { levels } = content;
  const several = levels.length > 1;
  const sheetLang = vocabLanguage(content, levels[0] ?? "standard");
  const printsZh = several ? levels.some((l) => vocabLanguage(content, l) !== "en") : sheetLang !== "en";
  /** `level`: that version only; without one the whole sheet, over any choice a version had. */
  const choose = (lang: WsVocabLang, level?: WsLevel) => {
    ws.setContent((c) =>
      level
        ? { ...c, vocabulary_language_by_level: { ...c.vocabulary_language_by_level, [level]: lang } }
        : { ...c, vocabulary_language: lang, vocabulary_language_by_level: undefined },
    );
    if (lang !== "en" && fill.missingZh) void fill.fill({ tables: true });
  };
  return (
    <ToolbarPopover label="顯示" panelLabel="顯示設定" panelClassName="ws-display-panel">
      <label className="check-row ws-show-objectives">
        <input
          type="checkbox"
          checked={content.show_objectives}
          disabled={disabled}
          onChange={(e) => ws.setContent((c) => ({ ...c, show_objectives: e.target.checked }))}
        />
        <span>顯示學習目標</span>
      </label>
      {isDiscover(content, ws.state?.settings) && (
        <p className="quiet-note ws-display-note">{DISCOVER_OBJECTIVES_NOTE}</p>
      )}
      <label className="check-row ws-vocab-at-end">
        <input
          type="checkbox"
          checked={content.vocabulary_at_end === true}
          disabled={tableOff}
          onChange={(e) => ws.setContent((c) => ({ ...c, vocabulary_at_end: e.target.checked }))}
        />
        <span>Key Vocabulary 放在學習單最後</span>
      </label>
      <fieldset className="ws-vocab-lang" disabled={tableOff}>
        <legend>Key Vocabulary 的字義</legend>
        {several
          ? levels.map((l) => (
              <label key={l} className="check-row">
                <span>{LEVEL_LABEL[l]}</span>
                <select value={vocabLanguage(content, l)} onChange={(e) => choose(e.target.value as WsVocabLang, l)}>
                  {VOCAB_LANGS.map((lang) => (
                    <option key={lang} value={lang}>
                      {VOCAB_LANG_LABEL[lang]}
                    </option>
                  ))}
                </select>
              </label>
            ))
          : VOCAB_LANGS.map((lang) => (
              <label key={lang} className="check-row">
                <input type="radio" name={radio} checked={sheetLang === lang} onChange={() => choose(lang)} />
                <span>{VOCAB_LANG_LABEL[lang]}</span>
              </label>
            ))}
      </fieldset>
      {!hasTable && (
        <p className="quiet-note ws-display-note">
          這份學習單沒有 Key Vocabulary（單字和字義的表），所以上面的位置和字義都不用選。題目旁的 Word bank 不受影響。
        </p>
      )}
      {hasTable && printsZh && fill.missingZh && !fill.filling && (
        <button
          type="button"
          className="text-link is-plain"
          disabled={disabled}
          onClick={() => void fill.fill({ tables: true })}
        >
          補上中文字義
        </button>
      )}
    </ToolbarPopover>
  );
}
