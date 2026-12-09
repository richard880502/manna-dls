import { useId, useRef, useState, type FormEvent, type ReactElement, type ReactNode } from "react";
import { api, errorMessage } from "../../api/client";
import type { MyCard, PreferenceAnswers } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { answersFrom, experienceYears, teachingYearsError } from "../../lib/preferences";
import { AvatarPicker } from "../avatar/AvatarPicker";
import { ErrorText, Loading } from "../common";
import { PUBLIC_NAME_MAX } from "../community/ShareNameField";
import { PreferenceField } from "../prefs/PreferenceField";
import { usePreferenceQuestions } from "../prefs/usePreferenceQuestions";
import { ProfileRow, WhoFixed, WhoSees, type Audience } from "./ProfileRow";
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
 * The parts of 個人檔案: 稱呼 and 公開名稱, 大頭貼, the card's own words (一句話介紹, 任教學段,
 * 科目), and 開始任教學年度 with its 年資. 個人設定 shows all but 大頭貼 (it sits on her profile card
 * at the top); each welcome step shows some.
 */
export type ProfilePart = "names" | "avatar" | "card" | "years";

const ALL_PARTS: readonly ProfilePart[] = ["names", "avatar", "card", "years"];

/**
 * 個人檔案 (#317, #339): one row per field, each with who sees it on the right (some fixed, the card's
 * items chosen between 只有我 and 其他老師), and one 儲存 for all of it (大頭貼 alone takes effect
 * when picked). Without the community there is no 公開名稱, 大頭貼, card or 誰看得到. A save sends
 * only what changed; when one part fails the others are kept, and the message names what was not
 * saved (a second 儲存 retries only that). With `saveBar` (個人設定) 儲存 shows only once something
 * changed, in a bar that stays at the bottom of the window, with 放棄修改 beside it.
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
  /** 個人設定: 儲存 floats up in a bar once something changed, instead of a button at the end. */
  saveBar?: boolean;
  /** Fixed ids for the fields (`{idPrefix}-public-name`, `{idPrefix}-intro`), so the card above can lead to them. */
  idPrefix?: string;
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
    saveBar = false,
    idPrefix,
  } = props;
  const { teacher, preferences, setPreferences, setDisplayName, setPublicName, communityEnabled } = useApp();
  const { questions, loaded, currentYear } = usePreferenceQuestions();
  const p1 = questions.find((q) => q.id === "P1");
  const autoId = useId();
  const uid = idPrefix ?? autoId;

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
  // What the line under the rows says after a save or a 放棄修改.
  const [done, setDone] = useState<"saved" | "discarded" | null>(null);
  const barRef = useRef<HTMLDivElement>(null);
  const doneRef = useRef<HTMLParagraphElement>(null);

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

  /** Whether the focus is on the bar's buttons now, before a save or 放棄修改 takes them away. */
  const focusInBar = () => barRef.current?.contains(document.activeElement) ?? false;

  /**
   * The bar goes away once there is nothing left to save. If its button had the focus, the focus
   * moves to the line saying what happened (always in the page) instead of being lost.
   */
  function keepFocus(fromBar: boolean) {
    if (fromBar) doneRef.current?.focus();
  }

  // The band the card would show, worked out from the form so it follows what she types.
  const years = showYears ? experienceYears(answers, currentYear) : null;
  const band = years === null ? null : yearsBand(years);

  function editCard(next: Partial<CardFields>) {
    setCardEdit((current) => ({ ...current, ...next }));
    setDone(null);
  }

  /** 放棄修改: every field back to what is stored. */
  function discard() {
    const fromBar = focusInBar();
    setName(null);
    setPublicNameDraft(null);
    setAnswers(null);
    setCardEdit({});
    setError(null);
    setDone("discarded");
    keepFocus(fromBar);
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    const fromBar = focusInBar();
    setError(null);
    setDone(null);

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
    setDone("saved");
    keepFocus(fromBar);
    onSaved?.();
  }

  const avatarName = teacher?.public_name?.trim() || teacher?.display_name?.trim() || teacher?.research_id || "";
  // Who sees what is only a question while the community is on.
  const who = (node: ReactNode) => (communityEnabled ? node : undefined);
  const audience = (shown: boolean): Audience => (shown ? "others" : "me");
  const showBar = saveBar && (dirty || error !== null);

  return (
    <form className="settings-form profile-form" onSubmit={(e) => void save(e)}>
      {showNames && (
        <ProfileRow label="稱呼" htmlFor={`${uid}-name`} who={who(<WhoFixed who="me" />)} hint="首頁會這樣稱呼你。">
          <input
            id={`${uid}-name`}
            className="text-input"
            value={name}
            maxLength={20}
            disabled={busy}
            onChange={(e) => {
              setName(e.target.value);
              setDone(null);
            }}
          />
        </ProfileRow>
      )}

      {showPublicName && (
        <ProfileRow
          label="公開名稱"
          htmlFor={`${uid}-public-name`}
          who={<WhoFixed who="others" />}
          hint="分享作品時顯示的名字，也是名片上的名字。"
        >
          <input
            id={`${uid}-public-name`}
            className="text-input"
            value={publicName}
            maxLength={PUBLIC_NAME_MAX}
            placeholder="例如：小林老師"
            disabled={busy}
            onChange={(e) => {
              setPublicNameDraft(e.target.value);
              setDone(null);
            }}
          />
        </ProfileRow>
      )}

      {showAvatar && (
        <ProfileRow
          label="大頭貼"
          labelId={`${uid}-avatar`}
          who={<WhoFixed who="others" />}
          hint="選了就生效，不用按儲存。"
        >
          <div role="group" aria-labelledby={`${uid}-avatar`}>
            <AvatarPicker name={avatarName} />
          </div>
        </ProfileRow>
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

            <ProfileRow
              label="一句話介紹"
              htmlFor={`${uid}-intro`}
              hintId={`${uid}-intro-hint`}
              hint={`${[...fields.intro].length} / ${INTRO_MAX} 字。請不要寫學生的姓名或其他個資。`}
              who={
                <WhoSees
                  what="一句話介紹"
                  value={audience(fields.show_intro)}
                  disabled={busy}
                  onChange={(next) => editCard({ show_intro: next === "others" })}
                />
              }
            >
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
            </ProfileRow>

            <ProfileRow
              label="任教學段"
              htmlFor={`${uid}-stage`}
              who={
                <WhoSees
                  what="任教學段"
                  value={audience(fields.show_stage)}
                  disabled={busy}
                  onChange={(next) => editCard({ show_stage: next === "others" })}
                />
              }
            >
              <input
                id={`${uid}-stage`}
                className="text-input"
                maxLength={STAGE_MAX}
                value={fields.stage}
                placeholder="例如：高中"
                disabled={busy}
                onChange={(e) => editCard({ stage: e.target.value })}
              />
            </ProfileRow>

            <ProfileRow
              label="科目"
              htmlFor={`${uid}-subject`}
              who={
                <WhoSees
                  what="科目"
                  value={audience(fields.show_subject)}
                  disabled={busy}
                  onChange={(next) => editCard({ show_subject: next === "others" })}
                />
              }
            >
              <input
                id={`${uid}-subject`}
                className="text-input"
                maxLength={SUBJECT_MAX}
                value={fields.subject}
                placeholder="例如：英文"
                disabled={busy}
                onChange={(e) => editCard({ subject: e.target.value })}
              />
            </ProfileRow>
          </>
        ))}

      {showYears &&
        (loaded ? (
          p1 ? (
            <>
              <ProfileRow label="開始任教學年度" labelId={`${uid}-years`} who={who(<WhoFixed who="me" />)}>
                <PreferenceField
                  question={p1}
                  answers={answers}
                  onChange={(next) => {
                    setAnswers(next);
                    setDone(null);
                  }}
                  currentYear={currentYear}
                  disabled={busy}
                  hideId
                  labelledBy={`${uid}-years`}
                />
              </ProfileRow>
              {communityEnabled && fields !== null && (
                <ProfileRow
                  label="年資"
                  hint={
                    band
                      ? "由學年度換算，其他老師只會看到這個區間。"
                      : "填了開始任教學年度，才能讓其他老師看到年資。"
                  }
                  who={
                    <WhoSees
                      what="年資"
                      value={audience(fields.show_years && band !== null)}
                      disabled={busy || band === null}
                      onChange={(next) => editCard({ show_years: next === "others" })}
                    />
                  }
                >
                  <p className="profile-row-value">{band ?? "—"}</p>
                </ProfileRow>
              )}
            </>
          ) : null
        ) : (
          <Loading />
        ))}

      {/* Kept even when empty, so a screen reader hears the text when it arrives. */}
      <p className="field-hint profile-done" role="status" tabIndex={-1} ref={doneRef}>
        {done === "saved" ? "已儲存。" : done === "discarded" ? "已放棄修改，回到儲存的內容。" : ""}
      </p>

      {saveBar ? (
        showBar && (
          <div className="save-bar" ref={barRef}>
            {error ? <ErrorText message={error} /> : <p className="save-bar-note">有還沒儲存的修改</p>}
            <div className="save-bar-actions">
              <button type="button" className="secondary-button" disabled={busy} onClick={discard}>
                放棄修改
              </button>
              <button type="submit" className="primary-button" disabled={busy}>
                {busy ? "儲存中…" : saveLabel}
              </button>
            </div>
          </div>
        )
      ) : (
        <>
          <ErrorText message={error} />
          <div className="button-row">
            <button type="submit" className="primary-button" disabled={busy}>
              {busy ? "儲存中…" : saveLabel}
            </button>
            {actions}
          </div>
        </>
      )}
    </form>
  );
}
