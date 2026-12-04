import type { DiffSegment } from "../../api/types";

/** Text with the newly written parts marked (light purple); removed parts are not shown. */
export function DiffText({ segments }: { segments: DiffSegment[] }) {
  return (
    <>
      {segments
        .filter((s) => s.kind !== "removed")
        .map((s, i) =>
          s.kind === "added" ? (
            <mark key={i} className="diff-added">
              {s.text}
            </mark>
          ) : (
            <span key={i}>{s.text}</span>
          ),
        )}
    </>
  );
}

/** 教之前 / 下次再教 side by side; the purple text in the second column is what was added. */
export function BeforeAfter({ before, after }: { before: string; after: DiffSegment[] }) {
  return (
    <div className="before-after">
      <div className="before-after-col is-before">
        <p className="before-after-label">教之前</p>
        <p className="before-after-text">{before.trim() ? before : "（當時沒有寫）"}</p>
      </div>
      <div className="before-after-col is-after">
        <p className="before-after-label">下次再教・紫色是新增的</p>
        <p className="before-after-text">
          <DiffText segments={after} />
        </p>
      </div>
    </div>
  );
}
