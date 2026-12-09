import type { ReactNode } from "react";
import { keyVocabularyGroups } from "../../lib/worksheet";

/** One row to draw: the cells are nodes, so the editor can put inputs in them. */
export interface KeyVocabularyRow {
  id: string;
  task: boolean;
  word: ReactNode;
  pos: ReactNode;
  meaning: ReactNode;
  /** The teacher's extra column (the word-list level); only drawn when `extraHead` is given. */
  extra?: ReactNode;
  /** The editor: the controls of a last column (刪除); only drawn when `actionsHead` is given. */
  actions?: ReactNode;
}

/**
 * Key Vocabulary: Content (the key words of the text) and Academic (the task words of the
 * instructions) side by side, each a `Word | POS | Meaning` table; stacked on a narrow screen;
 * one column only when the other group is empty. The student preview and the editor draw it the
 * same way (the exports print the same two tables). The editor adds `groupFooter` (「新增單字」
 * after each group) and `actionsHead` (the column of row controls): then both groups are drawn,
 * an empty one included, and the layout is the two-column one.
 */
export function KeyVocabulary({
  rows,
  label,
  extraHead,
  groupFooter,
  actionsHead,
}: {
  rows: KeyVocabularyRow[];
  /** The tables' accessible name: 「字詞表 B」 */
  label: string;
  extraHead?: ReactNode;
  /** The editor: both groups are drawn even when empty, each followed by this node (「新增單字」). */
  groupFooter?: (title: "Content" | "Academic") => ReactNode;
  /** The header of a last column for row controls; rows give `actions`. */
  actionsHead?: ReactNode;
}) {
  const groups = keyVocabularyGroups(rows);
  const both: Array<{ title: "Content" | "Academic"; rows: KeyVocabularyRow[] }> = [
    { title: "Content", rows: groups.find((g) => g.title === "Content")?.rows ?? [] },
    { title: "Academic", rows: groups.find((g) => g.title === "Academic")?.rows ?? [] },
  ];
  const shown = groupFooter ? both : groups;
  if (shown.length === 0) return null;
  const two = shown.length === 2;
  return (
    <div className="ws-keyvocab">
      <h4 className="ws-keyvocab-title">Key Vocabulary</h4>
      <div className={`ws-keyvocab-cols${two ? " is-two" : ""}`}>
        {shown.map((g) => (
          <div key={g.title} className="ws-keyvocab-col">
            <p className="ws-keyvocab-group">{g.title}</p>
            <table className="ws-vocab" aria-label={two ? `${label}（${g.title}）` : label}>
              <thead>
                <tr>
                  <th scope="col">Word</th>
                  <th scope="col">POS</th>
                  <th scope="col">Meaning</th>
                  {extraHead && <th scope="col">{extraHead}</th>}
                  {actionsHead && (
                    <th scope="col" className="ws-keyvocab-actions">
                      {actionsHead}
                    </th>
                  )}
                </tr>
              </thead>
              <tbody>
                {g.rows.map((r) => (
                  <tr key={r.id}>
                    <td>{r.word}</td>
                    <td className="ws-keyvocab-pos">{r.pos}</td>
                    <td>{r.meaning}</td>
                    {extraHead && <td>{r.extra}</td>}
                    {actionsHead && (
                      <td className="ws-keyvocab-actions">{r.actions}</td>
                    )}
                  </tr>
                ))}
              </tbody>
            </table>
            {groupFooter && <div className="ws-keyvocab-add">{groupFooter(g.title)}</div>}
          </div>
        ))}
      </div>
    </div>
  );
}
