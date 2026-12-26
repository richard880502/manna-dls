import { WordFamilyCard } from "../worksheet/WordFamilyCard";
import type { WsSheetSupport } from "../../api/types";

/**
 * One support box of a worksheet block.
 *
 * Organizer boxes used to print as plain text ("Organizer: Message: Okay.") with
 * no table to write in, and report checklists had no boxes to tick, so the server
 * now sends an optional `layout`. Drawing that layout here keeps the on-screen
 * preview in step with the PDF and DOCX output (issue #289). With no layout we
 * fall back to the raw content, so older sheets render exactly as before.
 */
export function SupportBox({ support }: { support: WsSheetSupport }) {
  const heading = support.heading ?? support.kind;
  if (heading === "Word family" && support.content.startsWith("Word: ")) {
    return <WordFamilyCard content={support.content} />;
  }
  const layout = support.layout;

  return (
    <div className="ws-support">
      <p className="ws-support-head">{heading}</p>
      {layout?.kind === "fields" ? (
        <>
          {layout.caption?.map((line, i) => (
            // oxlint-disable-next-line react/no-array-index-key -- caption lines have no id
            <p key={i} className="prep-pre">
              {line}
            </p>
          ))}
          <table className="ws-support-chart" aria-label={`${heading} chart`}>
            <tbody>
              {layout.rows.map((row, i) => (
                // oxlint-disable-next-line react/no-array-index-key -- rows have no id on the sheet
                <tr key={i}>
                  <th scope="row">{row.label}</th>
                  <td className={row.given === "" ? "is-blank" : undefined}>{row.given}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      ) : layout?.kind === "checklist" ? (
        <ul className="ws-checklist">
          {layout.items.map((item, i) => (
            // oxlint-disable-next-line react/no-array-index-key -- items have no id on the sheet
            <li key={i}>
              <span className="ws-tick" aria-hidden="true" />
              {item}
            </li>
          ))}
        </ul>
      ) : (
        <p className="prep-pre">{support.content}</p>
      )}
    </div>
  );
}
