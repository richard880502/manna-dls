import { useId, useState, type FormEvent } from "react";
import { Link, Navigate } from "react-router";
import { api, errorMessage } from "../api/client";
import type { MyCard, MyCardInput, TeacherCardProfile } from "../api/types";
import { ErrorText, Loading } from "../components/common";
import { TeacherCardHeader } from "../components/community/TeacherCardView";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useLoad } from "../lib/useLoad";

/** The server's limits. Counted in Unicode characters, not UTF-16 units. */
export const INTRO_MAX = 60;
export const STAGE_MAX = 20;
export const SUBJECT_MAX = 20;

/**
 * What the 「王老師」 card will show, computed from the form (not the saved card) so the preview
 * updates while she types. Everything follows the server's rules: the PI hiding the card wins over
 * everything, the 「說明文字與資源」 switch hides the text items, and 年資 is the only item that
 * survives that switch. Returns null when nothing but the name and the works would be shown.
 */
export function previewProfile(form: MyCardInput, card: MyCard): TeacherCardProfile | null {
  if (card.hidden) return null;
  const textShown = card.text_shown;
  const intro = textShown && form.show_intro && form.intro.trim() ? form.intro.trim() : null;
  const stage = textShown && form.show_stage && form.stage.trim() ? form.stage.trim() : null;
  const subject = textShown && form.show_subject && form.subject.trim() ? form.subject.trim() : null;
  const years = form.show_years && card.years ? card.years : null;
  const tags = textShown
    ? card.tags.filter((tag) => form.card_tags.includes(tag.id)).map((tag) => tag.label)
    : [];
  if (!intro && !stage && !subject && !years && tags.length === 0) return null;
  return { intro, stage, subject, years, tags };
}

/** The form as it would be right after loading this card (only the ticked tags are sent). */
function toForm(card: MyCard): MyCardInput {
  return {
    intro: card.intro,
    show_intro: card.show_intro,
    stage: card.stage,
    show_stage: card.show_stage,
    subject: card.subject,
    show_subject: card.show_subject,
    show_years: card.show_years,
    card_tags: card.tags.filter((tag) => tag.on_card).map((tag) => tag.id),
  };
}

/** A comparable string for the whole form; tag order must not count as a change. */
function formKey(form: MyCardInput): string {
  return JSON.stringify([
    form.intro,
    form.show_intro,
    form.stage,
    form.show_stage,
    form.subject,
    form.show_subject,
    form.show_years,
    [...form.card_tags].sort((a, b) => a - b),
  ]);
}

/** The server rejects over-long text; say it here first so she does not lose the form. */
function validate(form: MyCardInput): string | null {
  // [...s] splits by code point, so an emoji counts as one character like the server does.
  if ([...form.intro].length > INTRO_MAX) return `一句話介紹最多 ${INTRO_MAX} 個字。`;
  if ([...form.stage].length > STAGE_MAX) return `任教學段最多 ${STAGE_MAX} 個字。`;
  if ([...form.subject].length > SUBJECT_MAX) return `科目最多 ${SUBJECT_MAX} 個字。`;
  return null;
}

/**
 * 「我的名片」: the teacher decides what her 「王老師」 card shows (issue #313). Every item is off by
 * default, and the preview on the right is the real thing the other teachers would see.
 */
export function MyCardPage() {
  const { config, communityEnabled } = useApp();
  useDocumentTitle("我的名片");
  const { data, error, loading, setData } = useLoad(() => api.community.myCard(), "my-card");
  // The edits belong to the card they started from: a newly loaded (or saved) card starts the form
  // again from what it says, without an effect copying it over.
  const [edits, setEdits] = useState<{ from: MyCard; form: MyCardInput } | null>(null);
  const [busy, setBusy] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const uid = useId();

  // Typing changes this copy only; what is stored changes on 儲存.
  const form = data === null ? null : edits !== null && edits.from === data ? edits.form : toForm(data);

  if (config === null) return <Loading />;
  if (!communityEnabled) return <Navigate to="/" replace />;
  if (loading && !data) return <Loading label="載入名片…" />;
  if (error && !data) return <ErrorText message={error} />;
  if (!data || !form) return null;

  const surname = data.surname?.trim() ?? "";
  const surnameKey = surname ? data.surname_key : null;
  const dirty = formKey(form) !== formKey(toForm(data));
  const preview = previewProfile(form, data);

  const loaded = data;
  function patch(next: Partial<MyCardInput>) {
    setEdits((current) => ({
      from: loaded,
      form: { ...(current !== null && current.from === loaded ? current.form : toForm(loaded)), ...next },
    }));
    setSaved(false);
  }

  function toggleTag(id: number, on: boolean) {
    const ids = form?.card_tags ?? [];
    patch({ card_tags: on ? [...ids.filter((tagId) => tagId !== id), id] : ids.filter((tagId) => tagId !== id) });
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (!form) return;
    const bad = validate(form);
    if (bad) {
      setSaveError(bad);
      setSaved(false);
      return;
    }
    setBusy(true);
    setSaveError(null);
    setSaved(false);
    try {
      const next = await api.community.setMyCard(form);
      // The answer is the truth (the server trims and drops what is not public), so use it.
      setData(next);
      setEdits(null);
      setSaved(true);
    } catch (err) {
      setSaveError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="mycard-page">
      <h1>我的名片</h1>
      <p>
        其他老師在社群點你的名字，會看到你用同一個名字分享的作品。用「王老師」分享時，名片上還可以放下面這些資訊；每一項都要你勾選「放上名片」才會顯示，預設都不公開。
      </p>
      <p className="mycard-cards">
        你有兩張名片：代號（{data.research_id}）名片只列作品；
        {surnameKey
          ? `「${surname}老師」名片列作品和你選擇公開的資訊。`
          : "還沒有設定姓氏，所以還沒有「王老師」名片。先在右上角帳號選單「設定姓氏」。"}{" "}
        <Link to={`/community/teachers/${data.code_key}`}>看代號名片</Link>
        {surnameKey && (
          <>
            {" "}
            <Link to={`/community/teachers/${surnameKey}`}>看「{surname}老師」名片</Link>
          </>
        )}
      </p>
      {data.hidden && (
        <div className="notice notice-warn">
          主持人隱藏了你名片上的個人資訊，其他老師現在看不到；作品不受影響。有問題請聯絡研究團隊。
        </div>
      )}
      {!data.text_shown && (
        <div className="notice notice-info">
          社群的「說明文字與資源」目前關閉：名片上只列學習單，介紹、任教學段、科目和關鍵字暫時不會顯示；年資照常顯示。已存的內容不會刪除。
        </div>
      )}

      <form className="mycard-form" onSubmit={(event) => void save(event)}>
        <div className="mycard-row">
          <label className="field-label" htmlFor={`${uid}-intro`}>
            一句話介紹
          </label>
          <textarea
            id={`${uid}-intro`}
            rows={2}
            maxLength={INTRO_MAX}
            value={form.intro}
            placeholder="例如：喜歡用繪本帶閱讀理解"
            aria-describedby={`${uid}-intro-hint`}
            onChange={(e) => patch({ intro: e.target.value })}
          />
          <p className="field-hint" id={`${uid}-intro-hint`}>
            {[...form.intro].length} / {INTRO_MAX} 字。請不要寫學生的姓名或其他個資。
          </p>
          <label className="check-row">
            <input
              type="checkbox"
              checked={form.show_intro}
              onChange={(e) => patch({ show_intro: e.target.checked })}
            />{" "}
            放上名片
          </label>
        </div>

        <div className="mycard-row">
          <label className="field-label" htmlFor={`${uid}-stage`}>
            任教學段
          </label>
          <input
            id={`${uid}-stage`}
            maxLength={STAGE_MAX}
            value={form.stage}
            placeholder="例如：高中"
            onChange={(e) => patch({ stage: e.target.value })}
          />
          <label className="check-row">
            <input
              type="checkbox"
              checked={form.show_stage}
              onChange={(e) => patch({ show_stage: e.target.checked })}
            />{" "}
            放上名片
          </label>
        </div>

        <div className="mycard-row">
          <label className="field-label" htmlFor={`${uid}-subject`}>
            科目
          </label>
          <input
            id={`${uid}-subject`}
            maxLength={SUBJECT_MAX}
            value={form.subject}
            placeholder="例如：英文"
            onChange={(e) => patch({ subject: e.target.value })}
          />
          <label className="check-row">
            <input
              type="checkbox"
              checked={form.show_subject}
              onChange={(e) => patch({ show_subject: e.target.checked })}
            />{" "}
            放上名片
          </label>
        </div>

        <div className="mycard-row">
          <span className="field-label">年資</span>
          <label className="check-row">
            {/* Without a 開始任教學年度 the server has nothing to compute, so there is nothing to tick. */}
            <input
              type="checkbox"
              checked={form.show_years}
              disabled={data.years === null}
              onChange={(e) => patch({ show_years: e.target.checked })}
            />{" "}
            放上名片
          </label>
          <p className="field-hint">
            {data.years ? (
              <>會顯示「{data.years}」，不會顯示學年度。</>
            ) : (
              <>
                現在還沒有年資可以顯示。<Link to="/preferences">先到「我的備課偏好」填開始任教學年度</Link>。
              </>
            )}
          </p>
        </div>

        <fieldset className="mycard-row">
          <legend>我的關鍵字</legend>
          {data.tags.length === 0 ? (
            <p className="field-hint">還沒有關鍵字。可以在側邊欄的「我的關鍵字」新增。</p>
          ) : (
            data.tags.map((tag) => (
              <label className="check-row" key={tag.id}>
                <input
                  type="checkbox"
                  checked={form.card_tags.includes(tag.id)}
                  onChange={(e) => toggleTag(tag.id, e.target.checked)}
                />{" "}
                {tag.label}
              </label>
            ))
          )}
        </fieldset>

        <div className="mycard-actions">
          <button type="submit" className="primary-button" disabled={busy || !dirty}>
            儲存
          </button>
          <p className="field-hint" role="status">
            {saved ? "已儲存。" : dirty ? "有尚未儲存的變更。" : ""}
          </p>
        </div>
        <ErrorText message={saveError} />
      </form>

      <aside className="mycard-preview" aria-label="其他老師看到的樣子">
        <h2>其他老師看到的樣子</h2>
        <TeacherCardHeader
          name={surname ? `${surname}老師` : "王老師"}
          kind="surname"
          profile={preview}
          level={3}
        />
        {preview === null && (
          <p className="field-hint">目前名片上只有你的名字和分享的作品。</p>
        )}
        {!surnameKey && (
          <p className="field-hint">設定姓氏之後，這些資訊才會出現在「王老師」名片上。</p>
        )}
      </aside>
    </section>
  );
}
