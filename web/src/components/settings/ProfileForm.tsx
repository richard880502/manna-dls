import { useEffect, useId, useState, type FormEvent, type ReactElement, type ReactNode } from "react";
import { api, errorMessage } from "../../api/client";
import type { MyCard, PreferenceAnswers } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { answersFrom, experienceYears, teachingYearsError } from "../../lib/preferences";
import { AvatarPicker } from "../avatar/AvatarPicker";
import { ErrorText, Loading } from "../common";
import { PUBLIC_NAME_MAX } from "../community/ShareNameField";
import { PreferenceField } from "../prefs/PreferenceField";
import { usePreferenceQuestions } from "../prefs/usePreferenceQuestions";
import {
  INTRO_MAX,
  STAGE_MAX,
  SUBJECT_MAX,
  cardFields,
  cardFieldsError,
  cardInput,
  yearsBand,
  type CardFields,
} from "./myCard";

/**
 * The parts of 個人資料: 稱呼 and 公開名稱, 大頭貼, the card's own words (一句話介紹, 任教學段,
 * 科目), and 開始任教學年度 with its 年資. 個人設定 shows them all; each welcome step shows some.
 */
export type ProfilePart = "names" | "avatar" | "card" | "years";

const ALL_PARTS: readonly ProfilePart[] = ["names", "avatar", "card", "years"];

/**
 * 個人資料 (issue #317): every field once, each saying who sees it, the card's items each with
 * their own 「放上名片」, and one 儲存 for all of it (大頭貼 alone takes effect when picked). Without
 * the community there is no 公開名稱, 大頭貼 or card. A save sends only what changed; when one part
 * fails the others are kept, and the message names what was not saved (a second 儲存 retries only
 * that).
 */
export function ProfileForm(props: {
  parts?: readonly ProfilePart[];
  /** Her card as stored (`useMyCard`); null while it loads and without the community. */
  card: MyCard | null;
  cardError?: string | null;
  onCard: (card: MyCard) => void;
  /** "onboarding" in the welcome steps, "settings" elsewhere (the preferences version's source). */
  source?: "onboarding" | "settings";
  saveLabel?: string;
  onSaved?: () => void;
  actions?: ReactNode;
  /** Hears whether anything is typed but not saved (個人設定 says the card is not updated yet). */
  onDirtyChange?: (dirty: boolean) => void;
}): ReactElement {
  const {
    parts = ALL_PARTS,
    card,
    cardError = null,
    onCard,
    source = "settings",
    saveLabel = "儲存",
    onSaved,
    actions,
    onDirtyChange,
  } = props;
  const { teacher, preferences, setPreferences, setDisplayName, setPublicName, communityEnabled } = useApp();
  const { questions, loaded, currentYear } = usePreferenceQuestions();
  const p1 = questions.find((q) => q.id === "P1");
  const uid = useId();

  const showNames = parts.includes("names");
  const showPublicName = showNames && communityEnabled;
  const showAvatar = parts.includes("avatar") && communityEnabled;
  const showCard = parts.includes("card") && communityEnabled;
  const showYears = parts.includes("years");

  // Only what she typed is kept here; every other field follows what is stored (the preferences
  // and the card may arrive after the first render, and a save updates them).
  const initialName = teacher?.display_name ?? "";
  const initialPublicName = teacher?.public_name ?? "";
  const initialAnswers = answersFrom(preferences);
  const storedCard = card ? cardFields(card) : null;
  const [nameEdit, setName] = useState<string | null>(null);
  const [publicNameEdit, setPublicNameDraft] = useState<string | null>(null);
  const [answersEdit, setAnswers] = useState<PreferenceAnswers | null>(null);
  const [cardEdit, setCardEdit] = useState<Partial<CardFields>>({});
  const name = nameEdit ?? initialName;
  const publicName = publicNameEdit ?? initialPublicName;
  const answers = answersEdit ?? initialAnswers;
  const fields = storedCard ? { ...storedCard, ...cardEdit } : null;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  const nameChanged = showNames && name.trim() !== initialName.trim();
  const publicNameChanged = showPublicName && publicName.trim() !== initialPublicName.trim();
  const p1Changed =
    showYears &&
    (answers.teaching_start_year !== initialAnswers.teaching_start_year ||
      answers.teaching_break_years !== initialAnswers.teaching_break_years);
  const cardChanged =
    storedCard !== null &&
    (Object.keys(cardEdit) as (keyof CardFields)[]).some((key) => cardEdit[key] !== storedCard[key]);
  const dirty = nameChanged || publicNameChanged || p1Changed || cardChanged;

  useEffect(() => {
    onDirtyChange?.(dirty);
  }, [dirty, onDirtyChange]);

  // The band the card would show, worked out from the form so it follows what she types.
  const years = showYears ? experienceYears(answers, currentYear) : null;
  const band = years === null ? null : yearsBand(years);

  function editCard(next: Partial<CardFields>) {
    setCardEdit((current) => ({ ...current, ...next }));
    setSaved(false);
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    setError(null);
    setSaved(false);

    const yearsError = p1Changed ? teachingYearsError(answers, currentYear) : null;
    const wordsError = cardChanged && fields ? cardFieldsError(fields) : null;
    if (yearsError || wordsError) {
      setError(yearsError ?? wordsError);
      return;
    }
    // Nothing to do: still tell the caller so the flow can move on without a request.
    if (!dirty) {
      onSaved?.();
      return;
    }

    setBusy(true);
    // Each part is saved on its own and forgets its edits once saved, so after a failure the next
    // 儲存 sends only what is still missing.
    const failed: string[] = [];
    let tried = 0;
    async function attempt(label: string, run: () => Promise<void>) {
      tried += 1;
      try {
        await run();
      } catch (err) {
        failed.push(`${label}（${errorMessage(err)}）`);
      }
    }
    if (nameChanged) {
      await attempt("稱呼", async () => {
        await setDisplayName(name.trim() || null);
        setName(null);
      });
    }
    if (publicNameChanged) {
      await attempt("公開名稱", async () => {
        await setPublicName(publicName.trim() || null);
        setPublicNameDraft(null);
      });
    }
    if (p1Changed) {
      await attempt("開始任教學年度", async () => {
        // Send only P1 but merge into the latest saved answers, so P2–P6 are never lost.
        const savedPrefs = await api.savePreferences({
          answers: {
            ...answersFrom(preferences),
            teaching_start_year: answers.teaching_start_year,
            teaching_break_years: answers.teaching_break_years,
          },
          skipped: false,
          source,
        });
        setPreferences(savedPrefs);
        setAnswers(null);
      });
    }
    if (cardChanged && card && fields) {
      await attempt("名片上的資訊", async () => {
        // The answer is the truth (the server trims what she typed), so it replaces the card.
        onCard(await api.community.setMyCard(cardInput(card, fields)));
        setCardEdit({});
      });
    }
    setBusy(false);

    if (failed.length > 0) {
      setError(`沒有存到：${failed.join("、")}。${failed.length < tried ? "其他的已經儲存。" : ""}`);
      return;
    }
    setSaved(true);
    onSaved?.();
  }

  const avatarName = teacher?.public_name?.trim() || teacher?.display_name?.trim() || teacher?.research_id || "";

  return (
    <form className="settings-form profile-form" onSubmit={(e) => void save(e)}>
      {showNames && (
        <div className="field">
          <label className="field-label" htmlFor={`${uid}-name`}>
            稱呼
          </label>
          <input
            id={`${uid}-name`}
            className="text-input"
            value={name}
            maxLength={20}
            disabled={busy}
            onChange={(e) => {
              setName(e.target.value);
              setSaved(false);
            }}
          />
          <p className="field-hint">只有你看得到，首頁會這樣稱呼你。</p>
        </div>
      )}

      {showPublicName && (
        <div className="field">
          <label className="field-label" htmlFor={`${uid}-public-name`}>
            公開名稱
          </label>
          <input
            id={`${uid}-public-name`}
            className="text-input"
            value={publicName}
            maxLength={PUBLIC_NAME_MAX}
            placeholder="例如：小林老師"
            disabled={busy}
            onChange={(e) => {
              setPublicNameDraft(e.target.value);
              setSaved(false);
            }}
          />
          <p className="field-hint">其他老師看得到：用公開名稱分享時顯示這個名字，也是你名片上的名字。</p>
        </div>
      )}

      {showAvatar && (
        <div className="field" role="group" aria-labelledby={`${uid}-avatar`}>
          <span className="field-label" id={`${uid}-avatar`}>
            大頭貼
          </span>
          <p className="field-hint">其他老師看得到。選了就生效，不用按儲存。</p>
          <AvatarPicker name={avatarName} />
        </div>
      )}

      {showCard &&
        (fields === null ? (
          cardError ? (
            <ErrorText message={cardError} />
          ) : (
            <Loading label="載入名片…" />
          )
        ) : (
          <>
            {card?.hidden && (
              <div className="notice notice-warn">
                主持人隱藏了你名片上的個人資訊和大頭貼，其他老師現在看不到；作品不受影響。有問題請聯絡研究團隊。
              </div>
            )}
            {card && !card.text_shown && (
              <div className="notice notice-info">
                社群的「說明文字與資源」目前關閉：名片上暫時不會顯示介紹、任教學段、科目和關鍵字，年資照常顯示。已存的內容不會刪除。
              </div>
            )}

            <div className="field">
              <label className="field-label" htmlFor={`${uid}-intro`}>
                一句話介紹
              </label>
              <textarea
                id={`${uid}-intro`}
                rows={2}
                maxLength={INTRO_MAX}
                value={fields.intro}
                placeholder="例如：喜歡用繪本帶閱讀理解"
                disabled={busy}
                aria-describedby={`${uid}-intro-hint`}
                onChange={(e) => editCard({ intro: e.target.value })}
              />
              <p className="field-hint" id={`${uid}-intro-hint`}>
                {[...fields.intro].length} / {INTRO_MAX} 字。請不要寫學生的姓名或其他個資。勾選「放上名片」後其他老師看得到。
              </p>
              <OnCard
                what="一句話介紹"
                checked={fields.show_intro}
                disabled={busy}
                onChange={(on) => editCard({ show_intro: on })}
              />
            </div>

            <div className="field">
              <label className="field-label" htmlFor={`${uid}-stage`}>
                任教學段
              </label>
              <input
                id={`${uid}-stage`}
                className="text-input"
                maxLength={STAGE_MAX}
                value={fields.stage}
                placeholder="例如：高中"
                disabled={busy}
                onChange={(e) => editCard({ stage: e.target.value })}
              />
              <p className="field-hint">勾選「放上名片」後其他老師看得到。</p>
              <OnCard
                what="任教學段"
                checked={fields.show_stage}
                disabled={busy}
                onChange={(on) => editCard({ show_stage: on })}
              />
            </div>

            <div className="field">
              <label className="field-label" htmlFor={`${uid}-subject`}>
                科目
              </label>
              <input
                id={`${uid}-subject`}
                className="text-input"
                maxLength={SUBJECT_MAX}
                value={fields.subject}
                placeholder="例如：英文"
                disabled={busy}
                onChange={(e) => editCard({ subject: e.target.value })}
              />
              <p className="field-hint">勾選「放上名片」後其他老師看得到。</p>
              <OnCard
                what="科目"
                checked={fields.show_subject}
                disabled={busy}
                onChange={(on) => editCard({ show_subject: on })}
              />
            </div>
          </>
        ))}

      {showYears &&
        (loaded ? (
          p1 ? (
            <div className="field">
              <PreferenceField
                question={p1}
                answers={answers}
                onChange={(next) => {
                  setAnswers(next);
                  setSaved(false);
                }}
                currentYear={currentYear}
                disabled={busy}
                hideId
              />
              {communityEnabled && fields !== null && (
                <>
                  <p className="field-hint">
                    學年度只有你看得到。
                    {band
                      ? `勾選「放上名片」後，其他老師會看到年資「${band}」。`
                      : "填了開始任教學年度，才能把年資放上名片。"}
                  </p>
                  <OnCard
                    what="年資"
                    checked={fields.show_years && band !== null}
                    disabled={busy || band === null}
                    onChange={(on) => editCard({ show_years: on })}
                  />
                </>
              )}
            </div>
          ) : null
        ) : (
          <Loading />
        ))}

      <ErrorText message={error} />
      {saved ? (
        <p className="field-hint" role="status">
          已儲存。
        </p>
      ) : null}

      <div className="button-row">
        <button type="submit" className="primary-button" disabled={busy}>
          {busy ? "儲存中…" : saveLabel}
        </button>
        {actions}
      </div>
    </form>
  );
}

/**
 * 「放上名片」 next to one item. Every one on the page reads the same, so the item's name is added
 * for screen readers (「放上名片：科目」).
 */
export function OnCard(props: {
  what: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}): ReactElement {
  const { what, checked, disabled = false, onChange } = props;
  return (
    <label className="check-row on-card">
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      放上名片<span className="sr-only">：{what}</span>
    </label>
  );
}
