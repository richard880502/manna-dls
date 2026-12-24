import { useId, useState } from "react";
import type { SaveWorksheetMaterialRequest, WorksheetMaterial } from "../../api/types";
import { EDIT_TEXT, PICK_PARAGRAPHS, selectedLine } from "../../lib/longMaterial";
import { SelectionLine } from "../material/LongMaterial";
import { MaterialContent } from "../material/MaterialViewer";

/** What the page hands to whatever fills the material slot. */
export interface MaterialPaneProps {
  material: WorksheetMaterial;
  /** The 大題 of the exam paper used, when that can be said (#676). */
  section?: string | null;
  /** Stores pasted text as this worksheet's material. Resolves to false when it was not stored. */
  onReplace: (body: SaveWorksheetMaterialRequest) => Promise<boolean>;
  /** The worksheet is being generated: the material cannot change now. */
  locked: boolean;
  /** 修改課文: opens the text of the library material for editing. */
  onEditText?: () => void;
  /** 只選要用的段落: opens the paragraph picker. */
  onPickParagraphs?: () => void;
}

/** 修改課文, 只選要用的段落 and how much of the material is used, under the material. */
function MaterialTools({ material, section, locked, onEditText, onPickParagraphs }: MaterialPaneProps) {
  const selected = material.source.selected_ids;
  const total = material.source.total_paragraphs;
  return (
    <>
      {selected && typeof total === "number" && (
        <SelectionLine disabled={locked} onChange={() => onPickParagraphs?.()}>
          {section ? `教材：${material.title}｜${section}` : selectedLine(selected.length, total)}
        </SelectionLine>
      )}
      <p className="quiet-note material-tools">
        {onEditText && (
          <button type="button" className="text-link is-plain" disabled={locked} onClick={onEditText}>
            {EDIT_TEXT}
          </button>
        )}
        {onPickParagraphs && !selected && (
          <button type="button" className="text-link is-plain" disabled={locked} onClick={onPickParagraphs}>
            {PICK_PARAGRAPHS}
          </button>
        )}
      </p>
    </>
  );
}

function PasteForm({
  material,
  onReplace,
  onDone,
  locked,
}: MaterialPaneProps & { onDone?: () => void }) {
  const ids = useId();
  const [title, setTitle] = useState(material.title);
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);

  async function submit() {
    setSending(true);
    const ok = await onReplace({ title: title.trim(), text });
    setSending(false);
    if (ok) onDone?.();
  }

  return (
    <form
      className="ws-paste"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <label className="field-label" htmlFor={`${ids}-title`}>
        教材標題
      </label>
      <input id={`${ids}-title`} type="text" value={title} onChange={(e) => setTitle(e.target.value)} />
      <label className="field-label" htmlFor={`${ids}-text`}>
        貼上教材文字
      </label>
      <textarea
        id={`${ids}-text`}
        className="print-input"
        rows={10}
        lang="en"
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      <div className="actions">
        <button type="submit" className="secondary-button" disabled={sending || locked || text.trim() === ""}>
          {sending ? "儲存中…" : "使用這份教材"}
        </button>
        {onDone && (
          <button type="button" className="text-link is-plain" onClick={onDone}>
            取消
          </button>
        )}
      </div>
    </form>
  );
}

/** Where the worksheet's text came from, said under it. */
function sourceNote(material: WorksheetMaterial): string {
  const inLibrary = Boolean(material.source.material_id);
  if (material.source.kind === "lesson_sop") return inLibrary ? "從課例帶入的教材。" : "從課例帶入的教材（帶入當時的內容）。";
  if (material.source.kind === "library") return "從你的教材庫取用的教材。";
  return inLibrary ? "你貼上的教材，已放進你的教材庫。" : "你貼上的教材。";
}

/**
 * 課文 beside the conversation (#345): this worksheet's own text, whatever it came from, with what
 * the full editor page's column offers (修改課文 and 只選要用的段落 for a library text, 換教材 for
 * any). The panel around it has the heading and 收起課文, so this has neither.
 */
export function WorksheetTextPanel(props: MaterialPaneProps) {
  const { material, locked } = props;
  const [replacing, setReplacing] = useState(false);
  const empty = material.paragraphs.length === 0;
  const libraryId = material.source.material_id ?? null;
  const title = material.title.trim();

  if (replacing) {
    return (
      <div className="ws-text-panel">
        <p className="quiet-note">貼上新的教材會取代目前這一份；已經產生的學習單不會自動改變。</p>
        <PasteForm {...props} onDone={() => setReplacing(false)} />
      </div>
    );
  }
  if (empty) {
    return (
      <div className="ws-text-panel">
        <p className="quiet-note">還沒有教材。貼上這份學習單要用的文字，Manna 才有東西可以讀。</p>
        <PasteForm {...props} />
      </div>
    );
  }
  return (
    <div className="ws-text-panel">
      {libraryId ? (
        // The library's text with the teacher's notes; notes marked 「提供給 AI」 are what the
        // generator passes to the model. Only the part this worksheet uses.
        <MaterialContent materialId={libraryId} only={material.source.selected_ids} />
      ) : (
        <article className="material-sheet" lang="en" aria-label={`${title || "教材"}原文`}>
          {title && <p className="material-title">{title}</p>}
          {material.paragraphs.map((p, i) => (
            <p key={p.id} data-n={i + 1}>
              {p.text}
            </p>
          ))}
        </article>
      )}
      <p className="quiet-note">
        {sourceNote(material)}
        {material.source.note ? `來源：${material.source.note}。` : ""}
        {libraryId
          ? "勾了「提供給 AI」的註記會在產生時參考；註記不會出現在學習單上。"
          : "教材不會出現在學習單上，也不會被改動。"}
      </p>
      <MaterialTools {...props} />
      <p className="quiet-note">
        <button type="button" className="text-link is-plain" disabled={locked} onClick={() => setReplacing(true)}>
          換教材
        </button>
      </p>
    </div>
  );
}
