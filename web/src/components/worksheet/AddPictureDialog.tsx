import { useId, useState, type FormEvent } from "react";
import { ErrorText } from "../common";
import { Dialog, useDialogGuard } from "../Dialog";
import "./addPicture.css";
import { PICTURE_ACCEPT } from "../../lib/worksheet";

/** What the dialog hands to `onAdd`: the teacher's own file, or a sentence for Manna to draw. */
export type NewPicture = { file: File; caption?: string } | { description: string; caption?: string };

const PROMPT_CHARS = 300;
const CAPTION_CHARS = 80;

type Source = "upload" | "draw";

/** The block already has 2 slots: nothing to fill in, only the notice and 關閉. */
function FullNotice({ onClose }: { onClose: () => void }) {
  return (
    <form className="add-picture-form" aria-label="加一張圖" onSubmit={(event) => event.preventDefault()}>
      <p>這一區已經有 2 個圖片位置了。可以在原本的圖上按「重畫」或「換成我的圖」。</p>
      <div className="button-row">
        <button type="button" className="text-link is-plain" onClick={onClose}>
          知道了
        </button>
      </div>
    </form>
  );
}

function AddPictureForm({
  region,
  drawEnabled,
  onAdd,
  onClose,
}: {
  region: string;
  drawEnabled: boolean;
  onAdd: (picture: NewPicture) => Promise<string | null>;
  onClose: () => void;
}) {
  const id = useId();
  const [source, setSource] = useState<Source>("upload");
  const [file, setFile] = useState<File | null>(null);
  const [description, setDescription] = useState("");
  const [caption, setCaption] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const dirty = file !== null || description !== "" || caption !== "";
  const requestClose = useDialogGuard({ busy, dirty });

  async function send(picture: NewPicture) {
    setBusy(true);
    setError(null);
    const message = await onAdd(picture);
    if (message) {
      setError(message);
      setBusy(false);
      return;
    }
    onClose();
  }

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    const text = caption.trim();
    const cap = text === "" ? undefined : text;
    if (source === "upload") {
      if (!file) {
        setError("請選擇要上傳的圖片。");
        return;
      }
      void send({ file, caption: cap });
      return;
    }
    const trimmed = description.trim();
    if (trimmed === "") {
      setError("請寫一句要畫什麼。");
      return;
    }
    void send({ description: trimmed, caption: cap });
  }

  return (
    <form className="add-picture-form" aria-label={`在 ${region} 加一張圖`} onSubmit={onSubmit}>
      {drawEnabled ? (
        <fieldset>
          <legend>圖從哪裡來</legend>
          <div className="add-picture-source">
            <label>
              <input
                type="radio"
                name={`${id}-source`}
                value="upload"
                checked={source === "upload"}
                disabled={busy}
                onChange={() => setSource("upload")}
              />
              上傳我的圖
            </label>
            <label>
              <input
                type="radio"
                name={`${id}-source`}
                value="draw"
                checked={source === "draw"}
                disabled={busy}
                onChange={() => setSource("draw")}
              />
              請 Manna 畫
            </label>
          </div>
        </fieldset>
      ) : (
        <p className="field-hint">這個環境沒有開啟 AI 產圖，可以上傳自己的圖。</p>
      )}

      {source === "upload" ? (
        <>
          <label className="field-label" htmlFor={`${id}-file`}>
            選擇圖片
          </label>
          <input
            id={`${id}-file`}
            type="file"
            accept={PICTURE_ACCEPT}
            disabled={busy}
            onChange={(event) => setFile(event.target.files?.[0] ?? null)}
          />
          {file && <p className="field-hint">已選：{file.name}</p>}
        </>
      ) : (
        <>
          <label className="field-label" htmlFor={`${id}-description`}>
            要畫什麼
          </label>
          <textarea
            id={`${id}-description`}
            value={description}
            maxLength={PROMPT_CHARS}
            placeholder="例：兩位學生在教室裡看著一張地圖討論"
            disabled={busy}
            onChange={(event) => setDescription(event.target.value)}
          />
          <p className="field-hint">Manna 會畫成插圖，圖裡不會有文字；畫好會自動出現。</p>
        </>
      )}

      <label className="field-label" htmlFor={`${id}-caption`}>
        圖說（印在圖下方，可不填）
      </label>
      <input
        id={`${id}-caption`}
        type="text"
        value={caption}
        maxLength={CAPTION_CHARS}
        disabled={busy}
        onChange={(event) => setCaption(event.target.value)}
      />

      <ErrorText message={error} />

      <div className="button-row">
        <button className="primary-button" type="submit" disabled={busy}>
          {busy ? "正在加上去…" : "加上去"}
        </button>
        <button type="button" className="text-link is-plain" disabled={busy} onClick={requestClose ?? onClose}>
          取消
        </button>
      </div>
    </form>
  );
}

/**
 * 「加一張圖」: adds a NEW picture slot to one block of a worksheet, opened from the block's
 * 更多… menu (issue #355 part 1). The teacher uploads her own picture or asks Manna to draw one;
 * a message from `onAdd` stays in the dialog as an ErrorText, `null` closes it.
 */
export function AddPictureDialog({
  region,
  slotsUsed,
  drawEnabled,
  onAdd,
  onClose,
  returnFocus,
}: {
  region: string;
  slotsUsed: number;
  drawEnabled: boolean;
  onAdd: (picture: NewPicture) => Promise<string | null>;
  onClose: () => void;
  returnFocus: () => HTMLElement | null;
}) {
  return (
    <Dialog title={`在 ${region} 加一張圖`} returnFocus={returnFocus} onClose={onClose}>
      {slotsUsed >= 2 ? (
        <FullNotice onClose={onClose} />
      ) : (
        <AddPictureForm region={region} drawEnabled={drawEnabled} onAdd={onAdd} onClose={onClose} />
      )}
    </Dialog>
  );
}
