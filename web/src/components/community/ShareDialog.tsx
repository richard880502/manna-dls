import { useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { CommunityMine, CommunityShareName, CommunityShareState } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { Dialog, DialogCancel } from "../Dialog";
import { ErrorText } from "../common";
import { LinksField, NoteField, PicturesField, linksPayload, linksProblem, newLinkRow } from "./PostFields";
import { COPYRIGHT_LINE, PI_SEES_LINE, PRIVACY_LINE } from "./post";
import { ShareNameField, defaultShareName, savePublicNameFirst } from "./ShareNameField";
import { usePostPictures } from "./usePostPictures";

/**
 * Sharing a worksheet is the teacher's choice and nothing is shared before this dialog is
 * answered: it says what others will see and what they never will, asks how the name is shown
 * (her 公開名稱 or 匿名) and whether others may remix it, and says it can be withdrawn at any time.
 * Opened again for a shared worksheet it changes those two options, and with `onUnshared` it
 * also withdraws the share (我的備課, which has no switch of its own).
 *
 * With the second research switch on (說明與資源) it also takes a note, links and pictures for the
 * other teachers. A picked picture is uploaded at once but nobody else sees it until 分享／儲存設定
 * sends the list of pictures to keep; 取消 leaves the wall as it was (usePostPictures).
 */
export function ShareDialog({
  item,
  onClose,
  onShared,
  onUnshared,
}: {
  item: CommunityMine;
  onClose: () => void;
  onShared: (state: CommunityShareState) => void;
  /** Given: a shared worksheet's dialog has 撤回分享. */
  onUnshared?: (state: CommunityShareState) => void;
}) {
  const { teacher, setPublicName, communityResourcesEnabled: posts } = useApp();
  const [note, setNote] = useState(item.note ?? "");
  const [links, setLinks] = useState(() => (item.links ?? []).map(newLinkRow));
  const pictures = usePostPictures(item.images ?? [], (file) => api.community.addShareImage(item.id, file));
  const [name, setName] = useState<CommunityShareName>(() => defaultShareName(item.name, teacher?.public_name));
  const [publicName, setPublicNameDraft] = useState("");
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
      const missing = await savePublicNameFirst(name, Boolean(teacher?.public_name?.trim()), publicName, setPublicName);
      if (missing) {
        setError(missing);
        setBusy(false);
        return;
      }
      const state = await api.community.share(item.id, {
        shared: true,
        name,
        allow_remix: allowRemix,
        // Only while the switch is on: with it off the request is what it always was.
        ...(posts ? { note: note.trim(), links: linksPayload(links), images: pictures.ids() } : {}),
      });
      pictures.saved();
      onShared(state);
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  // This dialog's own uploads are not kept (`saved` is not called): withdrawing is not a save.
  async function unshare(done: (state: CommunityShareState) => void) {
    setError(null);
    setBusy(true);
    try {
      done(await api.community.share(item.id, { shared: false }));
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
        {item.hidden && <p className="com-hidden">主持人已將這則分享隱藏，其他老師現在看不到。</p>}
        <div className="com-share-lists">
          <div>
            <h3>其他老師看得到</h3>
            <ul>
              <li>學習單上印出來的內容（學生版，沒有參考答案和教師備註）</li>
              <li>標題，和你選的名稱（選公開名稱時，還有你的大頭貼和名片）</li>
              <li>被收藏和被改編的次數</li>
              {posts && <li>你寫的說明、附的連結和圖片</li>}
            </ul>
          </div>
          <div>
            <h3>其他老師看不到</h3>
            <ul>
              <li>你的班級、課例、教材庫和其他作品</li>
              <li>你給 Manna 的要求和備課對話</li>
              <li>你的研究代號</li>
              {posts && <li>圖片檔裡的拍攝資訊（例如地點）</li>}
            </ul>
          </div>
        </div>

        <ShareNameField group="share-name" name={name} onName={setName} publicName={publicName} onPublicName={setPublicNameDraft} />
        <p className="field-hint">{PI_SEES_LINE}</p>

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
            <p className="field-hint">
              學習單需要影片嗎？請在這裡附上網址，其他老師預覽或拿來改時都能開啟。私人「搭配資源」不會自動公開。
            </p>
            <p className="field-hint">{COPYRIGHT_LINE}</p>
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
            改編的老師會得到一份自己的副本，裡面有教材原文和參考答案，但沒有你的教師備註、你的名字和你的其他資料。之後你取消分享，已經做好的副本會留在他們那裡。
          </p>
        )}
        <p className="field-hint">隨時都可以撤回：取消分享後，其他老師馬上就看不到了。</p>
        <ErrorText message={error} />
        <div className="button-row">
          <button type="button" className="primary-button" disabled={busy || pictures.uploading} onClick={() => void submit()}>
            {item.shared ? "儲存設定" : "分享"}
          </button>
          <DialogCancel disabled={busy} />
          {item.shared && onUnshared && (
            <button
              type="button"
              className="text-link is-danger"
              disabled={busy || pictures.uploading}
              onClick={() => void unshare(onUnshared)}
            >
              撤回分享
            </button>
          )}
        </div>
      </div>
    </Dialog>
  );
}
