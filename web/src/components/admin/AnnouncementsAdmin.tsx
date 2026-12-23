import { useEffect, useId, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { AdminAnnouncement, AnnouncementInput, AnnouncementStatus } from "../../api/types";
import { date } from "../../lib/time";
import { useLoad } from "../../lib/useLoad";
import { InlineConfirm } from "../InlineConfirm";
import { ErrorText, LoadError, Loading } from "../common";

const TITLE_MAX = 60;
const BODY_MAX = 2000;
const STATUS_LABELS: Record<AnnouncementStatus, string> = { draft: "草稿", published: "已發布", withdrawn: "已收回" };
const PUBLISH_QUESTION = "發布後，所有老師都會收到。要發布嗎？";
const WAYS = [
  { popup: true, label: "跳出視窗", hint: "下次打開首頁時跳出來，看過就不再出現；鈴鐺也留一則。" },
  { popup: false, label: "只放鈴鐺", hint: "不打斷老師，只在鈴鐺多一則。" },
];
const EMPTY: AnnouncementInput = { title: "", body: "", popup: true };

/** How long the server will find the text: trimmed, counted by character. */
function Counter({ text, max }: { text: string; max: number }) {
  const length = [...text.trim()].length;
  return <p className={length > max ? "field-hint announcement-over" : "field-hint"}>{length}／{max}</p>;
}

/** 後台管理 → 公告: what teachers are told about updates. */
export function AnnouncementsAdmin() {
  const ids = useId();
  const { data, error: loadError, reload } = useLoad(() => api.admin.listAnnouncements(), undefined, { keepPrevious: true });
  const [draft, setDraft] = useState<AnnouncementInput>(EMPTY);
  const [editing, setEditing] = useState<AdminAnnouncement | null>(null);
  const [busy, setBusy] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [listError, setListError] = useState<string | null>(null);
  const titleRef = useRef<HTMLInputElement>(null);

  const items = data?.items ?? [];
  // The list may have moved on (published from its row) since 修改 was pressed.
  const current = editing && (items.find((item) => item.id === editing.id) ?? editing);
  const sent = current !== null && current.status !== "draft";

  useEffect(() => {
    if (editing) titleRef.current?.focus();
  }, [editing]);

  function reset() {
    setEditing(null);
    setDraft(EMPTY);
    setFormError(null);
  }

  function startEdit(item: AdminAnnouncement) {
    setEditing(item);
    setDraft({ title: item.title, body: item.body, popup: item.popup });
    setFormError(null);
  }

  /** The typed words stay until the server has taken them. */
  async function submit(publish: boolean) {
    setBusy(true);
    setFormError(null);
    try {
      if (!current) {
        await api.admin.createAnnouncement({ ...draft, publish });
      } else {
        await api.admin.updateAnnouncement(current.id, draft);
        if (publish) await api.admin.publishAnnouncement(current.id);
      }
      reset();
    } catch (err) {
      setFormError(errorMessage(err));
    } finally {
      setBusy(false);
      reload();
    }
  }

  async function act(run: () => Promise<unknown>, done?: () => void) {
    setBusy(true);
    setListError(null);
    try {
      await run();
      done?.();
    } catch (err) {
      setListError(errorMessage(err));
    } finally {
      setBusy(false);
      reload();
    }
  }

  return (
    <>
      <section className="panel-card" aria-labelledby={`${ids}-form`}>
        <h2 id={`${ids}-form`}>{current ? "修改公告" : "寫公告"}</h2>
        <p className="field-hint">
          有新功能或要提醒老師的事，寫在這裡。發布後，現有的老師都會在鈴鐺看到；選「跳出視窗」的，下次打開首頁還會跳出來一次。
        </p>
        <form onSubmit={(event) => event.preventDefault()}>
          <label className="field-label" htmlFor={`${ids}-title`}>標題</label>
          <input
            id={`${ids}-title`}
            ref={titleRef}
            value={draft.title}
            onChange={(event) => setDraft({ ...draft, title: event.target.value })}
          />
          <Counter text={draft.title} max={TITLE_MAX} />
          <label className="field-label" htmlFor={`${ids}-body`}>內容</label>
          <textarea
            id={`${ids}-body`}
            rows={6}
            value={draft.body}
            onChange={(event) => setDraft({ ...draft, body: event.target.value })}
          />
          <Counter text={draft.body} max={BODY_MAX} />
          <fieldset className="announcement-way">
            <legend className="field-label">怎麼通知</legend>
            <div className="radio-rows">
              {WAYS.map((way) => (
                <label key={way.label}>
                  <input
                    type="radio"
                    name={`${ids}-way`}
                    checked={draft.popup === way.popup}
                    onChange={() => setDraft({ ...draft, popup: way.popup })}
                  />
                  <span>
                    {way.label}
                    <span className="meta">{way.hint}</span>
                  </span>
                </label>
              ))}
            </div>
          </fieldset>
          {sent && <p className="field-hint">已經看過的老師不會再收到通知。</p>}
          <div className="button-row">
            {sent ? (
              <button type="button" className="primary-button" disabled={busy} onClick={() => void submit(false)}>
                儲存修改
              </button>
            ) : (
              <>
                <InlineConfirm
                  variant="ghost"
                  triggerLabel="發布"
                  triggerClassName="primary-button"
                  groupLabel="確認發布"
                  question={PUBLISH_QUESTION}
                  confirmLabel="確定發布"
                  disabled={busy}
                  closeOnConfirm
                  onConfirm={() => void submit(true)}
                />
                <button type="button" className="secondary-button" disabled={busy} onClick={() => void submit(false)}>
                  存成草稿
                </button>
              </>
            )}
            {current && (
              <button type="button" className="ghost-button" disabled={busy} onClick={reset}>
                取消
              </button>
            )}
          </div>
          <ErrorText message={formError} />
        </form>
      </section>

      <section className="panel-card" aria-labelledby={`${ids}-list`}>
        <h2 id={`${ids}-list`}>所有公告</h2>
        {loadError && <LoadError message={loadError} retry={reload} />}
        {!data && !loadError && <Loading />}
        {data && items.length === 0 && <p className="field-hint">還沒有公告。</p>}
        <ErrorText message={listError} />
        <ul className="announcement-list">
          {items.map((item) => (
            <li key={item.id}>
              <h3>{item.title}</h3>
              <p className="field-hint">
                <span className="status-pill">{STATUS_LABELS[item.status]}</span>{" "}
                {[
                  item.popup ? "跳出視窗" : "只放鈴鐺",
                  date(item.published_at ?? item.created_at),
                  item.status === "published" ? `看過 ${item.seen}／${item.recipients} 位` : null,
                ].filter(Boolean).join("・")}
              </p>
              <details>
                <summary>看內容</summary>
                <p className="announcement-body">{item.body}</p>
              </details>
              <div className="button-row">
                {item.status !== "withdrawn" && (
                  <button
                    type="button"
                    className="ghost-button small-button"
                    aria-label={`修改「${item.title}」`}
                    disabled={busy}
                    onClick={() => startEdit(item)}
                  >
                    修改
                  </button>
                )}
                {item.status === "draft" && (
                  <>
                    <InlineConfirm
                      variant="ghost"
                      triggerLabel="發布"
                      triggerAria={`發布「${item.title}」`}
                      groupLabel="確認發布"
                      question={PUBLISH_QUESTION}
                      confirmLabel="確定發布"
                      disabled={busy}
                      closeOnConfirm
                      onConfirm={() => void act(() => api.admin.publishAnnouncement(item.id))}
                    />
                    <InlineConfirm
                      variant="ghost"
                      triggerAria={`刪除「${item.title}」`}
                      question="刪除這則草稿嗎？"
                      disabled={busy}
                      closeOnConfirm
                      onConfirm={() =>
                        void act(() => api.admin.deleteAnnouncement(item.id), () => {
                          if (editing?.id === item.id) reset();
                        })
                      }
                    />
                  </>
                )}
                {item.status === "published" && (
                  <InlineConfirm
                    variant="ghost"
                    triggerLabel="收回"
                    triggerAria={`收回「${item.title}」`}
                    groupLabel="確認收回"
                    question="收回後，老師就看不到這則公告了。要收回嗎？"
                    confirmLabel="確定收回"
                    disabled={busy}
                    closeOnConfirm
                    onConfirm={() => void act(() => api.admin.withdrawAnnouncement(item.id))}
                  />
                )}
                {item.status === "withdrawn" && (
                  <button
                    type="button"
                    className="ghost-button small-button"
                    aria-label={`重新發布「${item.title}」`}
                    disabled={busy}
                    onClick={() => void act(() => api.admin.publishAnnouncement(item.id))}
                  >
                    重新發布
                  </button>
                )}
              </div>
            </li>
          ))}
        </ul>
      </section>
    </>
  );
}
