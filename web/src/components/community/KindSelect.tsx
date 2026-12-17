import { useEffect, useId, useRef } from "react";

/** What 探索 and 我的收藏 show: 學習單 (the default, no parameter) or 資源 (`?kind=resources`). */
export type WallKind = "worksheets" | "resources";
const WALL_KINDS: ReadonlyArray<readonly [WallKind, string]> = [
  ["worksheets", "學習單"],
  ["resources", "資源"],
];

/**
 * 內容: the first control of the filter row on both walls (only while resources are on). Choosing
 * the other kind swaps the whole wall, this select included, so `refocus` puts focus back on the
 * new one: a keyboard user stays where she was.
 */
export function KindSelect({
  kind,
  refocus = false,
  onChange,
}: {
  kind: WallKind;
  refocus?: boolean;
  onChange: (kind: WallKind) => void;
}) {
  const id = useId();
  const ref = useRef<HTMLSelectElement>(null);
  useEffect(() => {
    if (refocus) ref.current?.focus();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when it mounts (the wall just chosen)
  }, []);
  return (
    <label className="lib-sort" htmlFor={`${id}-kind`}>
      內容
      <select ref={ref} className="is-small" id={`${id}-kind`} value={kind} onChange={(e) => onChange(e.target.value as WallKind)}>
        {WALL_KINDS.map(([key, label]) => (
          <option key={key} value={key}>
            {label}
          </option>
        ))}
      </select>
    </label>
  );
}
