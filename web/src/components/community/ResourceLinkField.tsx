import { useId, useState } from "react";
import { api } from "../../api/client";
import type { CommunityShareName, ResourceLinkKind, ResourceLinkRef, ResourceOwnLink } from "../../api/types";
import { useLoad } from "../../lib/useLoad";
import { ErrorText } from "../common";
import { SHARE_NAME_LABEL } from "./labels";
import { LESSON_NAME_LINE } from "./post";

export const sameLink = (a: ResourceLinkRef | null, b: ResourceLinkRef | null): boolean =>
  a === b || (a !== null && b !== null && a.kind === b.kind && a.id === b.id);

/**
 * 關聯（可以不選）: the resource goes with one of the teacher's own lessons or worksheets. The
 * choice is a link only: nothing of the lesson or worksheet is copied. What the other teachers
 * see of it is said here, honestly: a lesson shows by name; a worksheet only while it is on the
 * wall under the same name as the resource.
 */
export function ResourceLinkField({
  value,
  current,
  name,
  onChange,
}: {
  value: ResourceLinkRef | null;
  /** The link as the server last told the owner (to say what it points at). */
  current: ResourceOwnLink | undefined;
  name: CommunityShareName;
  onChange: (link: ResourceLinkRef | null) => void;
}) {
  const ids = useId();
  const [mode, setMode] = useState<"none" | ResourceLinkKind>(value?.kind ?? "none");
  const [unit, setUnit] = useState<number | null>(null);
  const units = useLoad(api.listUnits, undefined, { enabled: mode === "lesson" });
  const lessons = useLoad(() => api.listLessons(unit!), unit, { enabled: mode === "lesson" && unit !== null });
  const sheets = useLoad(() => api.listWorksheets(), undefined, { enabled: mode === "worksheet" });
  // Which of the worksheets are shared, and under which name: for the reminder below.
  const shares = useLoad(() => api.community.mine({ limit: 60 }), undefined, {
    enabled: mode === "worksheet",
    optional: true,
  });

  const pick = (next: "none" | ResourceLinkKind) => {
    setMode(next);
    if (next === "none") onChange(null);
    else if (value?.kind !== next) onChange(null);
  };
  const known = current && value && sameLink(value, current) ? current : null;
  const share = value?.kind === "worksheet" ? shares.data?.items.find((s) => s.id === value.id) : undefined;

  return (
    <fieldset className="com-fieldset">
      <legend>關聯（可以不選）</legend>
      <p className="field-hint">這則資源可以連到你的一個課例或一份學習單，看的老師比較知道怎麼用。</p>
      <label className="check-row">
        <input type="radio" name={`${ids}-mode`} checked={mode === "none"} onChange={() => pick("none")} />
        不關聯
      </label>
      <label className="check-row">
        <input type="radio" name={`${ids}-mode`} checked={mode === "lesson"} onChange={() => pick("lesson")} />
        我的課例
      </label>
      <label className="check-row">
        <input type="radio" name={`${ids}-mode`} checked={mode === "worksheet"} onChange={() => pick("worksheet")} />
        我的學習單
      </label>

      {mode !== "none" && known && (
        <p className="field-hint">
          目前連到：「{known.title}」{known.unit_title ? `（${known.unit_title}）` : ""}
        </p>
      )}

      {mode === "lesson" && (
        <>
          <p className="field-hint">{LESSON_NAME_LINE}只有名稱，看不到課例的內容。</p>
          <label className="field-label" htmlFor={`${ids}-unit`}>
            單元
          </label>
          <select
            id={`${ids}-unit`}
            value={unit ?? ""}
            onChange={(e) => setUnit(e.target.value === "" ? null : Number(e.target.value))}
          >
            <option value="">選一個單元</option>
            {(units.data ?? []).map((u) => (
              <option key={u.id} value={u.id}>
                {u.title}
              </option>
            ))}
          </select>
          {unit !== null && (
            <>
              <label className="field-label" htmlFor={`${ids}-lesson`}>
                課例
              </label>
              <select
                id={`${ids}-lesson`}
                value={value?.kind === "lesson" && (lessons.data ?? []).some((l) => l.id === value.id) ? value.id : ""}
                onChange={(e) => onChange(e.target.value === "" ? null : { kind: "lesson", id: Number(e.target.value) })}
              >
                <option value="">選一課</option>
                {(lessons.data ?? []).map((l) => (
                  <option key={l.id} value={l.id}>
                    {l.title}
                  </option>
                ))}
              </select>
            </>
          )}
          <ErrorText message={units.error ?? lessons.error} />
        </>
      )}

      {mode === "worksheet" && (
        <>
          <p className="field-hint">
            其他老師看得到這個關聯的條件：那份學習單也已經分享，而且顯示名稱和這則資源相同。
          </p>
          <label className="field-label" htmlFor={`${ids}-sheet`}>
            學習單
          </label>
          <select
            id={`${ids}-sheet`}
            value={value?.kind === "worksheet" ? value.id : ""}
            onChange={(e) => onChange(e.target.value === "" ? null : { kind: "worksheet", id: Number(e.target.value) })}
          >
            <option value="">選一份學習單</option>
            {(sheets.data ?? []).map((w) => (
              <option key={w.id} value={w.id}>
                {w.title.trim() || "未命名的學習單"}
              </option>
            ))}
          </select>
          {value?.kind === "worksheet" && shares.data !== null && (
            <p className="field-hint" role="status">
              {!share?.shared
                ? "這份學習單還沒有分享，其他老師暫時看不到這個關聯；分享之後才會出現。"
                : share.name !== name
                  ? `這份學習單用「${share.name ? SHARE_NAME_LABEL[share.name] : ""}」分享，和這則資源的「${SHARE_NAME_LABEL[name]}」不同，其他老師看不到這個關聯。要讓大家看到，請把兩邊改成相同。`
                  : "其他老師會在這則資源上看到這份學習單，可以直接打開預覽。"}
            </p>
          )}
          <ErrorText message={sheets.error} />
        </>
      )}
    </fieldset>
  );
}
