import { useId, useRef, type ChangeEvent, type ClipboardEvent } from "react";
import type { PostLink, PostLinkKind } from "../../api/types";
import { useBlobUrl } from "../../lib/useBlobUrl";
import { PostPicture } from "./PostText";
import {
  LINK_KINDS,
  LINK_KIND_LABEL,
  MAX_IMAGES,
  MAX_LABEL,
  MAX_LINKS,
  MAX_NOTE,
  MAX_URL,
  guessLinkKind,
  safeHttpUrl,
} from "./post";
import type { Pic, PostPictures } from "./usePostPictures";

/** One row of the links editor; `touched`: the teacher picked the type, so a new address keeps it. */
export interface LinkRow {
  key: number;
  url: string;
  label: string;
  kind: PostLinkKind;
  touched: boolean;
}

let rowKey = 0;
export const newLinkRow = (link?: PostLink): LinkRow => ({
  key: rowKey++,
  url: link?.url ?? "",
  label: link?.label ?? "",
  kind: link?.kind ?? "other",
  touched: link !== undefined,
});

/** What goes to the server: filled rows only, labels trimmed. */
export const linksPayload = (rows: LinkRow[]): PostLink[] =>
  rows.filter((r) => r.url.trim() !== "").map((r) => ({ url: r.url.trim(), label: r.label.trim(), kind: r.kind }));

/** The first thing wrong with the rows, in plain words (null: all fine). */
export function linksProblem(rows: LinkRow[]): string | null {
  for (const row of rows) {
    const url = row.url.trim();
    if (url === "") continue;
    if (url.length > MAX_URL) return `網址太長了（最多 ${MAX_URL} 個字）。`;
    if (!safeHttpUrl(url)) return `「${url}」不是網址。網址要以 http:// 或 https:// 開頭。`;
  }
  return null;
}

/** 說明文字: the textarea. Pasting a picture into it attaches the picture instead of typing. */
export function NoteField({
  label,
  value,
  onChange,
  pictures,
  pasteOk,
  required,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  pictures: PostPictures;
  /** False while the pictures cannot be taken (nothing to attach to). */
  pasteOk: boolean;
  required?: boolean;
}) {
  const id = useId();
  function onPaste(event: ClipboardEvent<HTMLTextAreaElement>) {
    if (!pasteOk) return;
    const files = Array.from(event.clipboardData.files).filter((f) => f.type.startsWith("image/"));
    if (files.length === 0) return;
    event.preventDefault();
    pictures.add(files);
  }
  const near = value.length > MAX_NOTE * 0.9;
  return (
    <div>
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <textarea
        id={id}
        rows={4}
        maxLength={MAX_NOTE}
        value={value}
        required={required}
        aria-describedby={near ? `${id}-count` : undefined}
        onChange={(e) => onChange(e.target.value)}
        onPaste={onPaste}
      />
      {near && (
        <p className="field-hint" id={`${id}-count`}>
          {value.length} / {MAX_NOTE} 字
        </p>
      )}
    </div>
  );
}

/** 連結: up to five rows of 網址, 名稱 (optional) and 類型 (guessed from the host, changeable). */
export function LinksField({ rows, onChange }: { rows: LinkRow[]; onChange: (rows: LinkRow[]) => void }) {
  const set = (key: number, change: Partial<LinkRow>) =>
    onChange(rows.map((r) => (r.key === key ? { ...r, ...change } : r)));
  return (
    <fieldset className="com-fieldset">
      <legend>連結</legend>
      {rows.length === 0 && <p className="field-hint">可以放影片、文章或網頁的連結（最多 {MAX_LINKS} 個）。</p>}
      {rows.map((row, i) => (
        <div className="com-link-row" key={row.key} role="group" aria-label={`連結 ${i + 1}`}>
          <label>
            <span className="sr-only">連結 {i + 1} 的網址</span>
            <input
              type="url"
              inputMode="url"
              autoComplete="off"
              placeholder="網址（https://…）"
              maxLength={MAX_URL}
              value={row.url}
              onChange={(e) => {
                const url = e.target.value;
                set(row.key, { url, ...(row.touched ? {} : { kind: guessLinkKind(url.trim()) }) });
              }}
            />
          </label>
          <label>
            <span className="sr-only">連結 {i + 1} 的名稱（可以不填）</span>
            <input
              type="text"
              autoComplete="off"
              placeholder="名稱（可以不填）"
              maxLength={MAX_LABEL}
              value={row.label}
              onChange={(e) => set(row.key, { label: e.target.value })}
            />
          </label>
          <label>
            <span className="sr-only">連結 {i + 1} 的類型</span>
            <select
              value={row.kind}
              onChange={(e) => set(row.key, { kind: e.target.value as PostLinkKind, touched: true })}
            >
              {LINK_KINDS.map((k) => (
                <option key={k} value={k}>
                  {LINK_KIND_LABEL[k]}
                </option>
              ))}
            </select>
          </label>
          <button
            type="button"
            className="text-link is-plain"
            aria-label={`移除連結 ${i + 1}`}
            onClick={() => onChange(rows.filter((r) => r.key !== row.key))}
          >
            移除
          </button>
        </div>
      ))}
      {rows.length < MAX_LINKS && (
        <button type="button" className="text-link is-plain" onClick={() => onChange([...rows, newLinkRow()])}>
          ＋ 新增連結
        </button>
      )}
    </fieldset>
  );
}

function Thumb({ pic, onRemove, onRetry, n }: { pic: Pic; onRemove: () => void; onRetry: () => void; n: number }) {
  const file = pic.file;
  // A picture still on this computer is shown from the file itself.
  const { url: local } = useBlobUrl(file && !pic.image ? `local-${pic.key}` : null, () =>
    file ? Promise.resolve(file) : Promise.reject(new Error("no file")),
  );
  return (
    <li className={`com-thumb is-${pic.state}`}>
      <div className="com-thumb-img">
        {pic.image ? (
          <PostPicture image={pic.image} alt={`圖片 ${n}`} />
        ) : local ? (
          <img src={local} alt={`圖片 ${n}`} />
        ) : null}
      </div>
      <p className="com-thumb-state" role="status">
        {pic.state === "uploading" && "上傳中…"}
        {pic.state === "queued" && "會在分享時上傳"}
        {pic.state === "failed" && (pic.error ?? "上傳失敗")}
      </p>
      <div className="com-thumb-acts">
        {pic.state === "failed" && (
          <button type="button" className="text-link is-plain" onClick={onRetry}>
            再試一次
          </button>
        )}
        <button
          type="button"
          className="text-link is-plain"
          aria-label={`移除圖片 ${n}`}
          disabled={pic.state === "uploading"}
          onClick={onRemove}
        >
          移除
        </button>
      </div>
    </li>
  );
}

/** 圖片: up to four, by the button (or pasted into the note). Thumbnails show progress and errors. */
export function PicturesField({ pictures }: { pictures: PostPictures }) {
  const input = useRef<HTMLInputElement>(null);
  const id = useId();
  function onPick(event: ChangeEvent<HTMLInputElement>) {
    pictures.add(Array.from(event.target.files ?? []));
    event.target.value = "";
  }
  return (
    <fieldset className="com-fieldset">
      <legend>圖片</legend>
      <p className="field-hint" id={`${id}-hint`}>
        最多 {MAX_IMAGES} 張，PNG、JPEG 或 WebP，每張 5 MB 以內。也可以直接在說明裡貼上圖片。加入或移除的圖片，按「分享」或「儲存」後才算數。圖片請只放你自己的。
      </p>
      {pictures.pics.length > 0 && (
        <ul className="com-thumbs" aria-label="已附的圖片">
          {pictures.pics.map((pic, i) => (
            <Thumb
              key={pic.key}
              pic={pic}
              n={i + 1}
              onRemove={() => pictures.remove(pic)}
              onRetry={() => pictures.retry(pic)}
            />
          ))}
        </ul>
      )}
      <input
        ref={input}
        className="sr-only"
        type="file"
        accept="image/png,image/jpeg,image/webp"
        multiple
        tabIndex={-1}
        aria-label="選擇圖片檔"
        onChange={onPick}
      />
      <button
        type="button"
        className="secondary-button"
        aria-describedby={`${id}-hint`}
        disabled={pictures.pics.length >= MAX_IMAGES}
        onClick={() => input.current?.click()}
      >
        加入圖片
      </button>
      {pictures.error && (
        <p className="error-text" role="alert">
          {pictures.error}
        </p>
      )}
    </fieldset>
  );
}
