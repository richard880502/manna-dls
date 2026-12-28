import type { ProcessItem } from "../../api/types";
import { groupProcess, type ProcessGroup } from "./process";

/**
 * The records an author shared, as the teacher who adopted the worksheet reads them: the same
 * beside a 大題 of the copy and in the author's own preview. The worksheet's versions are long, so
 * they come last and folded.
 */
export function SharedRecords({
  items,
  headings = false,
}: {
  items: readonly ProcessItem[];
  /** Name the block a part belongs to (not needed right beside that block). */
  headings?: boolean;
}) {
  const groups = groupProcess(items);
  return (
    <div className="shared-records">
      {groups
        .filter((g) => g.kind !== "version")
        .map((g) => (
          <div key={g.key} role="group" aria-label={g.name}>
            <p className="shared-records-group">{g.name}</p>
            <Records group={g} headings={headings} />
          </div>
        ))}
      {groups
        .filter((g) => g.kind === "version")
        .map((g) => (
          <details key={g.key}>
            <summary>
              {g.name}（{g.items.length} 筆）
            </summary>
            <Records group={g} headings={headings} />
          </details>
        ))}
    </div>
  );
}

function Records({ group, headings }: { group: ProcessGroup<ProcessItem>; headings: boolean }) {
  return group.items.map((item, i) => {
    const manna = item.kind === "chat" && !item.own;
    return (
      <div key={i} className={manna ? "shared-record is-manna" : "shared-record"}>
        <p className={manna ? "manna-label" : "shared-record-label"}>
          {manna && <span className="star" aria-hidden="true" />}
          {item.label}
        </p>
        {item.parts.map((part, n) => (
          <div key={n}>
            {headings && part.heading && <p className="shared-record-heading">{part.heading}</p>}
            <p className="com-text">{part.text}</p>
          </div>
        ))}
      </div>
    );
  });
}
