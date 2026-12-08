import { useId, useRef, useState } from "react";
import type { MaterialPurpose } from "../../api/types";
import { PASTED_MAX } from "../../lib/create";
import { UPLOAD_WARNING } from "../../lib/materials";
import { Dialog } from "../Dialog";
import { Icon, type IconName } from "../Icon";
import { useFirstOnPage } from "../OncePerPage";
import type { usePopover } from "../Popover";
import { LibraryStep, type MaterialChoice, type PickedMaterial } from "./MaterialChooser";

export type AttachWay = "upload" | "library" | "paste";

/** 「從教材挑選」 opens the library picker (平台教材 | 我的教材) instead of a dialog of its own. */
export const ATTACH_LABEL: Record<AttachWay, string> = {
  upload: "上傳檔案",
  library: "從教材挑選",
  paste: "貼上文字",
};

export const ARTICLE_WAYS: ReadonlyArray<readonly [AttachWay, string]> = [
  ["upload", ATTACH_LABEL.upload],
  ["library", ATTACH_LABEL.library],
  ["paste", ATTACH_LABEL.paste],
];

export function AttachMenu<W extends IconName>({
  id,
  label,
  icon,
  ways,
  menu: { open, toggle, close, rootRef, triggerRef, onBlur },
  disabled,
  onPick,
}: {
  id: string;
  label: string;
  icon: "paperclip" | "template";
  ways: ReadonlyArray<readonly [W, string]>;
  menu: ReturnType<typeof usePopover>;
  disabled: boolean;
  onPick: (way: W) => void;
}) {
  return (
    <div className="popover-root" ref={rootRef} onBlur={onBlur}>
      <button ref={triggerRef} type="button" className="tool-button" aria-expanded={open} aria-controls={id}
        disabled={disabled} onClick={toggle}>
        <Icon name={icon} />
        {label}
      </button>
      {open && (
        <div className="popover" id={id} role="group" aria-label={label}>
          {ways.map(([way, text]) => (
            <button key={way} type="button" className="popover-item" onClick={() => {
              close();
              onPick(way);
            }}>
              <Icon name={way} />
              {text}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** The privacy reminder, said once on the page (an upload form in a dialog may say it instead). */
export function PrivacyReminder() {
  const show = useFirstOnPage();
  if (!show) return null;
  return (
    <p className="material-warning attach-privacy" role="note">
      {UPLOAD_WARNING}
    </p>
  );
}

/** What a choice shows on its chip. */
export function choiceTitle(choice: MaterialChoice): string {
  if (choice.way === "paste") return choice.title.trim() || "貼上的文字";
  return choice.picked?.title.trim() || "未命名教材";
}

/**
 * The attached material inside a prompt card: which slot it fills when there are two (e.g.
 * 「範本：」), its title (and a short fact, e.g. 「3 區」) and ×.
 */
export function MaterialChip({
  label,
  title,
  meta,
  icon = "file",
  disabled,
  onRemove,
}: {
  label?: string;
  title: string;
  meta?: string;
  icon?: IconName;
  disabled?: boolean;
  onRemove: () => void;
}) {
  return (
    <span className="attach-chip" role="status">
      <Icon name={icon} />
      {label && <span className="attach-chip-label">{label}：</span>}
      <span className="attach-chip-title">{title}</span>
      {meta && <span className="attach-chip-meta">· {meta}</span>}
      <button
        type="button"
        className="attach-chip-remove"
        aria-label={`移除${label ?? ""}「${title}」`}
        disabled={disabled}
        onClick={onRemove}
      >
        <Icon name="close" />
      </button>
    </span>
  );
}

/** 貼上文字: a title (optional) and the text, attached when the teacher says so. */
function PasteForm({
  initial,
  onDone,
  onCancel,
}: {
  initial: { title: string; text: string };
  onDone: (title: string, text: string) => void;
  onCancel: () => void;
}) {
  const ids = useId();
  const [title, setTitle] = useState(initial.title);
  const [text, setText] = useState(initial.text);
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  const [canMerge, setCanMerge] = useState(false);

  function mergeLines() {
    const field = fieldRef.current;
    if (!field) return;
    const { selectionStart, selectionEnd, value } = field;
    const selected = value.slice(selectionStart, selectionEnd);
    if (!selected.includes("\n")) return;
    field.setRangeText(selected.replace(/[^\S\n]*\n\s*/g, " "), selectionStart, selectionEnd, "select");
    setText(field.value);
    setCanMerge(false);
    field.focus();
  }
  return (
    <form
      className="attach-paste"
      onSubmit={(event) => {
        event.preventDefault();
        if (text.trim()) onDone(title, text);
      }}
    >
      <PrivacyReminder />
      <label className="field-label" htmlFor={`${ids}-title`}>
        教材標題 <span className="optional-label">可以不填</span>
      </label>
      <input id={`${ids}-title`} type="text" maxLength={200} value={title} onChange={(e) => setTitle(e.target.value)} />
      <label className="field-label" htmlFor={`${ids}-text`}>
        貼上教材文字
      </label>
      <textarea
        ref={fieldRef}
        id={`${ids}-text`}
        className="print-input"
        rows={10}
        lang="en"
        maxLength={PASTED_MAX}
        value={text}
        aria-describedby={`${ids}-hint`}
        onChange={(e) => {
          setText(e.target.value);
          setCanMerge(false);
        }}
        onSelect={(event) => {
          const field = event.currentTarget;
          setCanMerge(field.value.slice(field.selectionStart, field.selectionEnd).includes("\n"));
        }}
      />
      <p className="field-hint" id={`${ids}-hint`}>
        段落之間請空一行。從 PDF 複製的文字若被切成幾行，可以選取那些行再合併。需要保留版面時，請上傳原始 PDF。
        請不要貼上學生姓名或其他個人資料。
      </p>
      <div className="button-row">
        <button type="button" className="secondary-button" aria-controls={`${ids}-text`}
          disabled={!canMerge} onClick={mergeLines}>
          合併選取的行
        </button>
        <button type="submit" className="primary-button" disabled={text.trim() === ""}>
          附上
        </button>
        <button type="button" className="text-link is-plain" onClick={onCancel}>
          取消
        </button>
      </div>
    </form>
  );
}

/**
 * 上傳檔案 or 貼上文字, in a dialog: MaterialChooser's steps without its big always-open form.
 * Ends with a material choice, or nothing when closed. (從教材挑選 is the LibraryPicker.)
 */
export function AttachDialog({
  way,
  purpose,
  pasted = { title: "", text: "" },
  returnFocus,
  onChoice,
  onClose,
}: {
  way: "upload" | "paste";
  /** An upload for a worksheet sample says so (`worksheet_sample`): it stays out of 我的教材. */
  purpose?: MaterialPurpose;
  /** What was pasted before, to edit it. */
  pasted?: { title: string; text: string };
  returnFocus?: () => HTMLElement | null;
  onChoice: (choice: MaterialChoice) => void;
  onClose: () => void;
}) {
  const take = (m: PickedMaterial) => onChoice({ way, picked: m, title: "", text: "" });
  return (
    <Dialog title={ATTACH_LABEL[way]} returnFocus={returnFocus} onClose={onClose}>
      {way === "paste" ? (
        <PasteForm
          initial={pasted}
          onCancel={onClose}
          onDone={(title, text) => onChoice({ way: "paste", picked: null, title, text })}
        />
      ) : (
        <div className="attach-step">
          <LibraryStep way="upload" purpose={purpose} onPicked={take} />
        </div>
      )}
    </Dialog>
  );
}
