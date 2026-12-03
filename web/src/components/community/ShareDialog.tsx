import { useEffect, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { CommunityMine, CommunityShareName, CommunityShareState, PostImage } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { Dialog, DialogCancel } from "../Dialog";
import { ErrorText } from "../common";
import { ANONYMOUS_NAME } from "./labels";
import { LinksField, NoteField, PicturesField, linksPayload, linksProblem, newLinkRow } from "./PostFields";
import { PRIVACY_LINE } from "./post";
import { usePostPictures } from "./usePostPictures";

/**
 * Sharing a worksheet is the teacher's choice and nothing is shared before this dialog is
 * answered: it says what others will see and what they never will, asks how the name is shown
 * (代號 or 匿名) and whether others may remix it, and says it can be withdrawn at any time.
 * Opened again for a shared worksheet it changes those two options.
 *
 * With the second research switch on (說明與資源) it also takes a note, links and pictures for the
 * other teachers; pictures go to the server as soon as they are picked, and `onPicturesChanged`
 * tells the list so that closing the dialog without sharing does not leave it out of date.
 */
export function ShareDialog({
  item,
  onClose,
  onShared,
  onPicturesChanged,
}: {
  item: CommunityMine;
  onClose: () => void;
  onShared: (state: CommunityShareState) => void;
  onPicturesChanged?: (images: PostImage[]) => void;
}) {
  const { teacher, communityResourcesEnabled: posts } = useApp();
  const [note, setNote] = useState(item.note ?? "");
  const [links, setLinks] = useState(() => (item.links ?? []).map(newLinkRow));
  const pictures = usePostPictures(item.images ?? [], (file) => api.community.addShareImage(item.id, file));
  const uploaded = pictures.pics.flatMap((p) => (p.image ? [p.image] : []));
  const uploadedIds = uploaded.map((i) => i.id).join(",");
  useEffect(() => {
    if (posts) onPicturesChanged?.(uploaded);
    // `uploaded` is derived from the ids that are compared here.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [uploadedIds]);
  const [name, setName] = useState<CommunityShareName>(item.name ?? "anonymous");
  const [allowRemix, setAllowRemix] = useState(item.shared ? item.allow_remix : true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit() {
    setError(null);
    const problem = posts ? linksProblem(links) : null;
    if (problem) {
      setError(problem);
      return;
    }
    setBusy(true);
    try {
      const state = await api.community.share(item.id, {
        shared: true,
        name,
        allow_remix: allowRemix,
        // Only while the switch is on: with it off the request is what it always was.
        ...(posts ? { note: note.trim(), links: linksPayload(links) } : {}),
      });
      onShared(state);
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  return (
    <Dialog title={item.shared ? "分享設定" : "分享這份學習單"} onClose={onClose} busy={busy || pictures.uploading}>
      <div className="com-share">
        <p>
          <strong>{item.title || "未命名的學習單"}</strong>
        </p>
        <div className="com-share-lists">
          <div>
            <h3>其他老師看得到</h3>
            <ul>
              <li>學習單上印出來的內容（學生版，沒有參考答案和教師備註）</li>
              <li>標題，和你選的名稱</li>
              <li>被收藏和被改編的次數</li>
              {posts && <li>你寫的說明、附的連結和圖片</li>}
            </ul>
          </div>
          <div>
            <h3>其他老師看不到</h3>
            <ul>
              <li>你的班級、課例、教材庫和其他作品</li>
              <li>你給 Manna 的要求和備課對話</li>
              <li>你選匿名時，你的研究代號</li>
              {posts && <li>圖片檔裡的拍攝資訊（例如地點）</li>}
            </ul>
          </div>
        </div>

        <fieldset className="com-share-field">
          <legend>名稱要怎麼顯示？</legend>
          <label className="check-row">
            <input type="radio" name="share-name" checked={name === "code"} onChange={() => setName("code")} />
            代號：顯示你的研究代號（{teacher?.research_id ?? ""}）
          </label>
          <label className="check-row">
            <input
              type="radio"
              name="share-name"
              checked={name === "anonymous"}
              onChange={() => setName("anonymous")}
            />
            匿名：顯示「{ANONYMOUS_NAME}」
          </label>
        </fieldset>

        {posts && (
          <>
            <NoteField
              label="想跟其他老師說的話（可以不填）"
              value={note}
              onChange={setNote}
              pictures={pictures}
              pasteOk
            />
            <p className="field-hint">例如：怎麼用、用在哪個班、哪裡好用。</p>
            <LinksField rows={links} onChange={setLinks} />
            <PicturesField pictures={pictures} />
            <p className="com-privacy">{PRIVACY_LINE}</p>
          </>
        )}

        <label className="check-row">
          <input type="checkbox" checked={allowRemix} onChange={(e) => setAllowRemix(e.target.checked)} />
          允許其他老師改編
        </label>
        {allowRemix && (
          <p className="field-hint">
            改編的老師會得到一份自己的副本，裡面有教材原文和參考答案，但沒有你的名字和你的其他資料。之後你取消分享，已經做好的副本會留在他們那裡。
          </p>
        )}
        <p className="field-hint">隨時都可以撤回：取消分享後，其他老師馬上就看不到了。</p>
        <ErrorText message={error} />
        <div className="button-row">
          <button type="button" className="primary-button" disabled={busy || pictures.uploading} onClick={() => void submit()}>
            {item.shared ? "儲存設定" : "分享"}
          </button>
          <DialogCancel disabled={busy} />
        </div>
      </div>
    </Dialog>
  );
}
