import { dateTime } from "../lib/time";
import { TeacherMemories } from "../components/prefs/TeacherMemories";
import { useState } from "react";
import { api, errorMessage } from "../api/client";
import type { PreferenceAnswers } from "../api/types";
import { ErrorText, Loading, Notice } from "../components/common";
import { LeaveConfirm, useLeaveGuard } from "../components/LeaveGuard";
import { PreferenceField } from "../components/prefs/PreferenceField";
import { usePreferenceQuestions } from "../components/prefs/usePreferenceQuestions";
import { useHabits } from "../components/prefs/useHabits";
import { useApp } from "../context/AppContext";
import { PREFERENCE_SOURCE_LABELS, answersFrom, teachingYearsError } from "../lib/preferences";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { MetaList } from "../components/MetaList";

const UNCONFIRMED_HABIT = "「新增一個習慣」裡的內容還沒確認，所以沒有存：按「整理後讓我確認」，確認後再儲存。";

/**
 * 我的備課偏好: P1–P5 on the left and 我的學習單設計習慣 on the right on a wide screen, one
 * column on a narrow one (#284). Nothing is saved until the one 「儲存我的偏好」 at the bottom
 * (#285): it saves a new preferences version (source "settings") when P1–P5 changed and
 * remembers the habits confirmed since. The page is optional and reached from the top bar.
 * P6 (班級特性) is not asked here: class traits are written once, on the class page. An earlier
 * P6 answer is kept as it was and saved again unchanged with every new version.
 */
export function PreferencesPage() {
  useDocumentTitle("我的備課偏好");
  const { preferences, preferencesStatus, setPreferences } = useApp();
  const { questions: allQuestions, loaded, currentYear } = usePreferenceQuestions();
  const questions = allQuestions.filter((q) => q.id !== "P6");
  const habits = useHabits();
  const [answers, setAnswers] = useState<PreferenceAnswers>(() => answersFrom(preferences));
  const [answersDirty, setAnswersDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [warning, setWarning] = useState<string | null>(null);
  const dirty = answersDirty || habits.dirty;
  const guard = useLeaveGuard(dirty);

  function change(next: PreferenceAnswers) {
    setAnswers(next);
    setAnswersDirty(true);
    setMessage(null);
  }

  /** Saves what can be saved; resolves to what went wrong (null when everything was kept). */
  async function save(): Promise<string | null> {
    setError(null);
    setMessage(null);
    setWarning(null);
    // P1 shows what is wrong next to the boxes; the save row only points there.
    if (teachingYearsError(answers, currentYear)) {
      const problem = "P1 的學年度或年數還要修正，修正後再儲存。";
      setError(problem);
      return problem;
    }
    if (!dirty) {
      setMessage("沒有新的變更，不用儲存。");
      return null;
    }
    setSaving(true);
    const done: string[] = [];
    const problems: string[] = [];
    if (answersDirty) {
      try {
        const saved = await api.savePreferences({ answers, skipped: false, source: "settings" });
        setPreferences(saved);
        setAnswers(answersFrom(saved));
        setAnswersDirty(false);
        done.push(`偏好存成第 ${saved.version_no} 版`);
      } catch (err) {
        problems.push(`偏好沒有存成功：${errorMessage(err)}`);
      }
    }
    if (habits.queued.length > 0) {
      const result = await habits.saveQueued();
      if (result.saved > 0) done.push(`記住 ${result.saved} 個新習慣`);
      if (result.unchanged > 0) done.push(`${result.unchanged} 個習慣本來就記住了`);
      for (const failed of result.failed) {
        problems.push(`「${failed.statement}」沒有記住：${failed.message} 原本的話已放回「新增一個習慣」，請再整理一次。`);
      }
    }
    setSaving(false);
    if (done.length > 0) setMessage(`已儲存（${done.join("、")}）。之後產生的建議與學習單會照新的設定。`);
    if (habits.unconfirmed) setWarning(UNCONFIRMED_HABIT);
    if (problems.length > 0) {
      setError(problems.join(" "));
      return problems.join(" ");
    }
    return habits.unconfirmed ? UNCONFIRMED_HABIT : null;
  }

  const versionFacts = preferences
    ? [
        `目前第 ${preferences.version_no} 版`,
        <time key="saved" dateTime={preferences.created_at}>
          {dateTime(preferences.created_at)}
        </time>,
        PREFERENCE_SOURCE_LABELS[preferences.source] ?? preferences.source,
        preferences.skipped ? "當時略過" : null,
      ]
    : ["尚未設定"];

  return (
    <section aria-labelledby="prefs-heading" className="prefs-page">
      <div className="page-intro">
        <h1 id="prefs-heading">我的備課偏好</h1>
        <MetaList className="quiet-note" items={versionFacts} />
        <p>
          想填再填。這些回答幫 Manna 調整建議的方式與長度；偏好只改「預設」，不會隱藏任何功能。班級特性寫在各班的班級頁。
        </p>
      </div>

      {preferencesStatus === "error" && (
        <Notice tone="warn">目前無法讀取你先前的偏好，下面顯示的是空白設定。</Notice>
      )}

      <div className="prefs-columns">
        <section className="prefs-panel" aria-labelledby="prefs-answers-heading">
          <h2 id="prefs-answers-heading">備課偏好</h2>
          {!loaded ? (
            <Loading />
          ) : (
            <div className="prefs-form">
              {questions.map((q) => (
                <PreferenceField
                  key={q.id}
                  question={q}
                  answers={answers}
                  onChange={change}
                  disabled={saving}
                  currentYear={currentYear}
                />
              ))}
            </div>
          )}
        </section>
        <TeacherMemories habits={habits} saving={saving} />
      </div>

      <div className="prefs-save-bar">
        <button type="button" className="primary-button" onClick={() => void save()} disabled={saving || !loaded}>
          {saving ? "儲存中…" : "儲存我的偏好"}
        </button>
        {dirty && <span className="status-pill prefs-dirty">有變更尚未儲存</span>}
        {message && <Notice tone="success">{message}</Notice>}
        {warning && <Notice tone="warn">{warning}</Notice>}
        <ErrorText message={error} />
      </div>
      <LeaveConfirm guard={guard} message="你改的偏好或確認好的習慣還沒儲存，離開這頁就不會保留。" onSave={save} />
    </section>
  );
}
