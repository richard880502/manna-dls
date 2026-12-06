import { useEffect, useState } from "react";
import { Link } from "react-router";
import { useApp } from "../../context/AppContext";
import { needsStartYear } from "../../lib/preferences";
import { readStored, START_YEAR_REMINDER_PREFIX, writeStored } from "../../lib/storage";

/**
 * #287: while P1 has no start year, 首頁 says so once per teacher on this device; it never blocks
 * anything. A teacher who chose a bracket under the old P1 is told that Manna keeps using it
 * until the year is filled in.
 */
export function StartYearReminder() {
  const { teacher, preferences, preferencesStatus } = useApp();
  const key = teacher ? `${START_YEAR_REMINDER_PREFIX}${teacher.id}` : null;
  const due = key !== null && preferencesStatus === "loaded" && needsStartYear(preferences) && readStored(key) !== "1";
  // Latched on the first render it is due, so marking it seen does not hide it during this visit.
  const [shownFor, setShownFor] = useState<string | null>(null);
  const [dismissed, setDismissed] = useState(false);
  if (due && shownFor !== key) setShownFor(key);

  useEffect(() => {
    if (shownFor) writeStored(shownFor, "1");
  }, [shownFor]);

  if (!key || shownFor !== key || dismissed) return null;
  const legacy = preferences?.answers?.experience;
  return (
    <div className="notice notice-info start-year-reminder" role="status">
      <p>
        {legacy
          ? "「我的備課偏好」的教學年資改成填開始任教的學年度，之後每年會自動更新。有空再補填就好；補填前，Manna 先沿用你之前選的年資。"
          : "有空的話，可以在「我的備課偏好」填上開始任教的學年度。這一題是選填，不填也能照常備課。"}
      </p>
      <div className="start-year-reminder-actions">
        <Link to="/preferences">去填寫</Link>
        <button type="button" className="text-link is-plain" onClick={() => setDismissed(true)}>
          知道了
        </button>
      </div>
    </div>
  );
}
