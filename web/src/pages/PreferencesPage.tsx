import { dateTime } from "../lib/time";
import { TeacherMemories } from "../components/prefs/TeacherMemories";
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { api, errorMessage } from "../api/client";
import type { PreferenceAnswers } from "../api/types";
import { ErrorText, Loading, Notice } from "../components/common";
import { LeaveConfirm, useLeaveGuard } from "../components/LeaveGuard";
import { PreferenceField } from "../components/prefs/PreferenceField";
import { usePreferenceQuestions } from "../components/prefs/usePreferenceQuestions";
import { useHabits } from "../components/prefs/useHabits";
import { useApp } from "../context/AppContext";
import { PREFERENCE_SOURCE_LABELS, answersFrom, teachingYearsError } from "../lib/preferences";
import { MetaList } from "../components/MetaList";

const UNCONFIRMED_HABIT = "「新增習慣」裡的內容還沒確認，所以沒有存：按「整理後讓我確認」，確認後再儲存。";
const UNCONFIRMED_SENTENCE = "Manna 整理成的那一句還沒按「確認」，所以沒有存：確認後再按「儲存我的偏好」。";
const FAILED_HABIT = "沒有記住的習慣要先按「重新整理」放回「新增習慣」，確認後才能儲存。";

/**
 * The 備課偏好 tab of 個人設定 (#597): P2–P5 as the main column and 我的學習單設計習慣 as a
 * narrower one beside it once the page is wide enough, one column otherwise (#284). Nothing is
 * saved until the one 「儲存我的偏好」 at the bottom (#285): it saves a new preferences version
 * (source "settings") when P2–P5 changed and remembers the habits confirmed since. The tab is
 * optional and reached from the top bar. P1 (開始任教學年度) is asked in 個人檔案; P6 (班級特性) is
 * not asked here: class traits are written once, on the class page. An earlier P1 or P6 answer is
 * kept as it was and saved again unchanged with every new version. The save bar floats only while
 * something is unsaved.
 */
export function PreferencesPanel() {
  const { preferences, preferencesStatus, setPreferences } = useApp();
  const { questions: allQuestions, loaded, currentYear } = usePreferenceQuestions();
  const questions = allQuestions.filter((q) => q.id !== "P6" && q.id !== "P1");
  const habits = useHabits();
  const [answers, setAnswers] = useState<PreferenceAnswers>(() => answersFrom(preferences));
  const [answersDirty, setAnswersDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [warning, setWarning] = useState<string | null>(null);
  const dirty = answersDirty || habits.dirty;
  // A queued habit that failed once is not saved again, so it does not make the page savable.
  const savable = answersDirty || habits.queued.some((h) => !h.error);
  const guard = useLeaveGuard(dirty);

  function change(next: PreferenceAnswers) {
    setAnswers(next);
    setAnswersDirty(true);
    setMessage(null);
    setWarning(null);
  }

  /** Saves what can be saved; resolves to what went wrong (null when everything was kept). */
  async function saveNow(): Promise<string | null> {
    setError(null);
    setMessage(null);
    setWarning(null);
    // P1 shows what is wrong next to the boxes; the save row only points there.
    if (teachingYearsError(answers, currentYear)) {
      const problem = "P1 的學年度或年數還要修正，修正後再儲存。";
      setError(problem);
      return problem;
    }
    if (!savable) {
      if (habits.unconfirmed) {
        setWarning(habits.candidates.length > 0 ? UNCONFIRMED_SENTENCE : UNCONFIRMED_HABIT);
      } else if (habits.queued.some((h) => h.error)) {
        setWarning(FAILED_HABIT);
      } else {
        setMessage("沒有新的變更，不用儲存。");
      }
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
    if (habits.queued.some((h) => !h.error)) {
      const result = await habits.saveQueued();
      if (result.saved > 0) done.push(`記住 ${result.saved} 個新習慣`);
      if (result.unchanged > 0) done.push(`${result.unchanged} 個習慣本來就記住了`);
      for (const failed of result.failed) {
        problems.push(
          failed.retry
            ? `「${failed.statement}」沒有記住：${failed.message} 它還在清單裡，再儲存一次就會再試。`
            : `「${failed.statement}」沒有記住：${failed.message} 它留在「確認好、等你儲存的習慣」裡，可以按「重新整理」放回「新增習慣」再確認一次。`,
        );
      }
    }
    setSaving(false);
    if (done.length > 0) setMessage(`已儲存（${done.join("、")}）。之後產生的建議與學習單會照新的設定。`);
    // Typed or written but not confirmed text is not saved, but it is not a failure either.
    if (habits.unconfirmed) {
      setWarning(habits.candidates.length > 0 ? UNCONFIRMED_SENTENCE : UNCONFIRMED_HABIT);
    }
    if (problems.length > 0) {
      setError(problems.join(" "));
      return problems.join(" ");
    }
    return null;
  }

  // The save in progress: a second request (the leave dialog's 「儲存後離開」, a double click) waits
  // for it instead of saving again.
  const running = useRef<Promise<string | null> | null>(null);
  function save(): Promise<string | null> {
    if (!running.current) {
      running.current = saveNow().finally(() => {
        running.current = null;
      });
    }
    return running.current;
  }

  // True from the leave dialog's 「儲存後離開」 until the dialog closes; the dialog then leaves by
  // itself, and proceeding twice would break react-router's blocker.
  const dialogSaving = useRef(false);

  // A link clicked while the page's own save ran: once nothing is left unsaved, go there.
  useEffect(() => {
    if (guard.blocker.state !== "blocked") {
      dialogSaving.current = false;
      return;
    }
    if (!dirty && !dialogSaving.current) {
      try {
        guard.blocker.proceed?.();
      } catch {
        // The dialog already reset or proceeded this blocker; react-router has moved on.
      }
    }
  }, [dirty, guard.blocker]);

  const saveFromDialog = () => {
    dialogSaving.current = true;
    return save();
  };

  const sourceLabel = preferences ? (PREFERENCE_SOURCE_LABELS[preferences.source] ?? preferences.source) : "";
  const versionFacts = preferences
    ? [
        `目前第 ${preferences.version_no} 版`,
        <time key="saved" dateTime={preferences.created_at}>
          {dateTime(preferences.created_at)}
        </time>,
        preferences.skipped ? `${sourceLabel}時略過` : sourceLabel,
      ]
    : ["尚未設定"];

  // Not savable: the box is still unconfirmed, or queued habits failed and leaving loses them.
  const lostParts = [
    habits.unconfirmed ? "「新增習慣」裡的內容還沒確認" : null,
    habits.queued.some((h) => h.error) ? "沒有記住的習慣還在「確認好、等你儲存的習慣」裡" : null,
  ].filter((part): part is string => part !== null);
  const savableMessage = `你改的偏好或確認好的習慣還沒儲存，離開這頁就不會保留。${
    habits.unconfirmed ? "「新增習慣」裡還沒確認的內容不會儲存。" : ""
  }${habits.queued.some((h) => h.error) ? "沒有記住的習慣也不會儲存。" : ""}`;
  // Not dirty: the moment before the effect proceeds, so the savable text is the right one.
  const leaveMessage = savable || !dirty ? savableMessage : `${lostParts.join("；")}，離開這頁就不會保留。`;

  return (
    <section aria-labelledby="prefs-heading" className="prefs-page">
      <div className="page-intro">
        <h2 id="prefs-heading">我的備課偏好</h2>
        <MetaList className="quiet-note" items={versionFacts} />
        <p>
          想填再填。這些回答幫 Manna 調整建議的方式與長度；偏好只改「預設」，不會隱藏任何功能。班級特性寫在各班的班級頁。開始任教學年度在「<Link to="/settings">個人檔案</Link>」。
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

      <div className={`prefs-save-bar${dirty ? " is-floating" : ""}`}>
        <button type="button" className="primary-button" onClick={() => void save()} disabled={saving || !loaded}>
          {saving ? "儲存中…" : "儲存我的偏好"}
        </button>
        <span className="prefs-save-note">偏好和確認好的習慣一起儲存。</span>
        {dirty && <span className="status-pill prefs-dirty">有變更尚未儲存</span>}
        {message && <Notice tone="success">{message}</Notice>}
        {warning && <Notice tone="warn">{warning}</Notice>}
        <ErrorText message={error} />
      </div>
      <LeaveConfirm guard={guard} message={leaveMessage} onSave={savable ? saveFromDialog : undefined} />
    </section>
  );
}
