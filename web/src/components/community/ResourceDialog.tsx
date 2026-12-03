import { useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { CommunityShareName, ResourceLinkRef, ResourceMine } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { Dialog, DialogCancel } from "../Dialog";
import { ErrorText } from "../common";
import { ANONYMOUS_NAME } from "./labels";
import { LinksField, NoteField, PicturesField, linksPayload, linksProblem, newLinkRow } from "./PostFields";
import { COPYRIGHT_LINE, MAX_NOTE, MAX_TITLE, PI_SEES_LINE, PRIVACY_LINE } from "./post";
import { ResourceLinkField, sameLink } from "./ResourceLinkField";
import { usePostPictures } from "./usePostPictures";

/**
 * 分享資源 (a post that is not a worksheet: a video, an article, a picture, with the teacher's own
 * words) and, with `item`, 編輯 of one of one's own.
 *
 * Pictures need a post to hang on. In a new resource they wait in the list; saving first creates
 * the post as a draft (`shared: false`), sends the pictures, and only then publishes it, so a
 * failed upload never leaves a half-finished post on the wall. If something fails after the post
 * exists the dialog keeps its id and the next try continues from there. In an existing resource a
 * picture is uploaded at once, but like a removal it only reaches the wall with 分享／儲存, whose
 * request carries the pictures to keep; 取消 leaves the post as it was (usePostPictures).
 */
export function ResourceDialog({
  item,
  onClose,
  onSaved,
}: {
  item?: ResourceMine;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { teacher } = useApp();
  const [title, setTitle] = useState(item?.title ?? "");
  const [body, setBody] = useState(item?.body ?? "");
  const [links, setLinks] = useState(() => (item?.links ?? []).map(newLinkRow));
  const [name, setName] = useState<CommunityShareName>(item?.name ?? "anonymous");
  const [postId, setPostId] = useState<number | null>(item?.id ?? null);
  // The link the post has on the server (or none yet) and the one the dialog shows.
  const [stored, setStored] = useState<ResourceLinkRef | null>(item?.link ? { kind: item.link.kind, id: item.link.id } : null);
  const [link, setLink] = useState<ResourceLinkRef | null>(stored);
  const pictures = usePostPictures(
    item?.images ?? [],
    postId === null ? null : (file) => api.community.resources.addImage(postId, file),
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const shared = item?.shared === true;

  const dirty =
    title !== (item?.title ?? "") ||
    body !== (item?.body ?? "") ||
    JSON.stringify(linksPayload(links)) !== JSON.stringify(item?.links ?? []) ||
    pictures.changed ||
    !sameLink(link, stored) ||
    postId !== (item?.id ?? null);

  async function submit(publish: boolean) {
    setError(null);
    const cleanTitle = title.trim();
    if (cleanTitle === "") return setError("請先寫一個標題。");
    const problem = linksProblem(links);
    if (problem) return setError(problem);
    const payload = linksPayload(links);
    // Whether the post should be on the wall when this is done.
    const target = shared || publish;
    // A draft may be only a title (the server's rule); what goes on the wall needs something to share.
    if (target && body.trim() === "" && payload.length === 0 && pictures.pics.length === 0)
      return setError("請至少寫一些內容、放一個連結或一張圖片。");

    setBusy(true);
    try {
      let id = postId;
      // What the server has as the link: a new post is created with the dialog's.
      let base = stored;
      const waiting = pictures.pics.some((p) => p.file !== undefined);
      if (id === null) {
        // With pictures still to send the post is a draft first.
        const made = await api.community.resources.create({
          title: cleanTitle,
          body: body.trim(),
          links: payload,
          shared: target && !waiting,
          ...(target && !waiting ? { name } : {}),
          ...(link ? { link } : {}),
        });
        id = made.id;
        setPostId(id);
        setStored(link);
        base = link;
        if (!waiting) {
          pictures.saved();
          return onSaved();
        }
      }
      const postForPictures = id;
      if (waiting && !(await pictures.flush((file) => api.community.resources.addImage(postForPictures, file)))) {
        setError("有圖片沒有傳成功。請處理圖片後再按一次。");
        setBusy(false);
        return;
      }
      // One request: the words, and the pictures to keep (published now, the others removed).
      await api.community.resources.update(id, {
        title: cleanTitle,
        body: body.trim(),
        links: payload,
        images: pictures.ids(),
        // Only a changed link is sent: absent keeps it, null removes it.
        ...(sameLink(link, base) ? {} : { link }),
        ...(target ? { shared: true, name } : {}),
      });
      setStored(link);
      pictures.saved();
      onSaved();
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  const working = busy || pictures.uploading;
  return (
    <Dialog title={item ? "編輯資源" : "分享資源"} onClose={onClose} busy={working} dirty={dirty}>
      <div className="com-share">
        <p className="field-hint">可以是一支影片、一篇文章、一張圖片，或你自己整理的小技巧。所有老師都看得到。</p>
        <div>
          <label className="field-label" htmlFor="resource-title">
            標題
          </label>
          <input
            id="resource-title"
            type="text"
            autoComplete="off"
            maxLength={MAX_TITLE}
            value={title}
            onChange={(e) => setTitle(e.target.value)}
          />
        </div>
        <NoteField
          label="內容"
          value={body}
          onChange={setBody}
          pictures={pictures}
          pasteOk={pictures.pics.length < 4}
        />
        <p className="field-hint">想說明用法、適合哪個班或哪個單元都可以。最多 {MAX_NOTE} 字。</p>
        <LinksField rows={links} onChange={setLinks} />
        <p className="field-hint">{COPYRIGHT_LINE}</p>
        <PicturesField pictures={pictures} />
        <ResourceLinkField value={link} current={item?.link} name={name} onChange={setLink} />

        <fieldset className="com-share-field">
          <legend>名稱要怎麼顯示？</legend>
          <label className="check-row">
            <input type="radio" name="resource-name" checked={name === "code"} onChange={() => setName("code")} />
            代號：顯示你的研究代號（{teacher?.research_id ?? ""}）
          </label>
          <label className="check-row">
            <input
              type="radio"
              name="resource-name"
              checked={name === "anonymous"}
              onChange={() => setName("anonymous")}
            />
            匿名：顯示「{ANONYMOUS_NAME}」
          </label>
        </fieldset>
        <p className="field-hint">{PI_SEES_LINE}</p>
        <p className="com-privacy">{PRIVACY_LINE}</p>
        <p className="field-hint">隨時都可以撤回：取消分享後，其他老師馬上就看不到了。</p>
        <ErrorText message={error} />
        <div className="button-row">
          <button type="button" className="primary-button" disabled={working} onClick={() => void submit(true)}>
            {shared ? "儲存" : "分享"}
          </button>
          {item && !shared && (
            <button type="button" className="secondary-button" disabled={working} onClick={() => void submit(false)}>
              只儲存，先不分享
            </button>
          )}
          <DialogCancel disabled={working} />
        </div>
      </div>
    </Dialog>
  );
}
