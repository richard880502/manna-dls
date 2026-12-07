import { useId, useState, type FormEvent, type ReactElement, type ReactNode } from "react";
import { api, errorMessage } from "../../api/client";
import type { PreferenceAnswers } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { answersFrom, teachingYearsError } from "../../lib/preferences";
import { ErrorText, Loading } from "../common";
import { PUBLIC_NAME_MAX } from "../community/ShareNameField";
import { PreferenceField } from "../prefs/PreferenceField";
import { usePreferenceQuestions } from "../prefs/usePreferenceQuestions";

/** 關於你: 稱呼, 公開名稱 and 開始任教學年度 (P1), saved with one button. */
export function AboutYouForm(props: {
  /** "onboarding" in the welcome flow, "settings" elsewhere (the preferences version's source). */
  source?: "onboarding" | "settings";
  saveLabel?: string;
  onSaved?: () => void;
  actions?: ReactNode;
}): ReactElement {
  const { source = "settings", saveLabel = "儲存", onSaved, actions } = props;
  const { teacher, preferences, setPreferences, setDisplayName, setPublicName } = useApp();
  const { questions, loaded, currentYear } = usePreferenceQuestions();
  const p1 = questions.find((q) => q.id === "P1");

  const nameId = useId();
  const publicNameId = useId();

  // Only what she typed is kept here; every other field follows the account as it is now (the
  // preferences may arrive after the first render, and a save updates the account). A field she
  // has not touched is never sent.
  const initialName = teacher?.display_name ?? "";
  const initialPublicName = teacher?.public_name ?? "";
  const initialAnswers = answersFrom(preferences);
  const [nameEdit, setName] = useState<string | null>(null);
  const [publicNameEdit, setPublicNameDraft] = useState<string | null>(null);
  const [answersEdit, setAnswers] = useState<PreferenceAnswers | null>(null);
  const name = nameEdit ?? initialName;
  const publicName = publicNameEdit ?? initialPublicName;
  const answers = answersEdit ?? initialAnswers;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  async function save(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    setError(null);
    setSaved(false);

    const yearsError = teachingYearsError(answers, currentYear);
    if (yearsError) {
      setError(yearsError);
      return;
    }

    const nextName = name.trim();
    const nextPublicName = publicName.trim();
    const nameChanged = nextName !== initialName.trim();
    const publicNameChanged = nextPublicName !== initialPublicName.trim();
    const p1Changed =
      answers.teaching_start_year !== initialAnswers.teaching_start_year ||
      answers.teaching_break_years !== initialAnswers.teaching_break_years;

    // Nothing to do: still tell the caller so the flow can move on without a request.
    if (!nameChanged && !publicNameChanged && !p1Changed) {
      onSaved?.();
      return;
    }

    setBusy(true);
    try {
      if (nameChanged) await setDisplayName(nextName || null);
      if (publicNameChanged) await setPublicName(nextPublicName || null);
      if (p1Changed) {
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
      }
      // The account now says what she typed.
      setName(null);
      setPublicNameDraft(null);
      setAnswers(null);
      setSaved(true);
      onSaved?.();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form className="settings-form" onSubmit={(e) => void save(e)}>
      <div className="field">
        <label className="field-label" htmlFor={nameId}>
          稱呼
        </label>
        <input
          id={nameId}
          className="text-input"
          value={name}
          maxLength={20}
          disabled={busy}
          onChange={(e) => {
            setName(e.target.value);
            setSaved(false);
          }}
        />
        <p className="field-hint">只有你自己看得到，首頁會這樣稱呼你。</p>
      </div>

      <div className="field">
        <label className="field-label" htmlFor={publicNameId}>
          公開名稱
        </label>
        <input
          id={publicNameId}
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
        <p className="field-hint">用公開名稱分享時其他老師看到的名字，也是你名片上的名字；不分享就不會顯示。</p>
      </div>

      {loaded ? (
        p1 ? (
          <PreferenceField
            question={p1}
            answers={answers}
            onChange={(next) => {
              setAnswers(next);
              setSaved(false);
            }}
            currentYear={currentYear}
            disabled={busy}
          />
        ) : null
      ) : (
        <Loading />
      )}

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
