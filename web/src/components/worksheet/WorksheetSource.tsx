import { Fragment } from "react";
import { Link } from "react-router";
import type { WorksheetState } from "../../api/types";
import { OwnerName } from "../community/OwnerName";

const sheetName = (title: string) => title.trim() || "未命名的學習單";

/**
 * Where a worksheet came from: 「改編自…」 (one teacher's worksheet, or several put together) and
 * 「依版型…」. Under the title on the full editor page; in the toolbar's ⓘ beside the conversation
 * (#345). Nothing when it was made from scratch.
 */
export function WorksheetSource({
  state,
}: {
  state: Pick<WorksheetState, "remixed_from" | "composed_from" | "template">;
}) {
  const { remixed_from: remixed, composed_from: composed, template } = state;
  return (
    <>
      {remixed && (
        <p className="quiet-note ws-remix-line">
          改編自「{sheetName(remixed.title)}」（
          <OwnerName name={remixed.owner_name} ownerKey={remixed.owner_key} />）
        </p>
      )}
      {composed.length > 0 && (
        <p className="quiet-note ws-remix-line">
          改編自
          {composed.map((from, i) => (
            <Fragment key={from.id}>
              {i > 0 && "、"}「{sheetName(from.title)}」（
              <OwnerName name={from.owner_name} ownerKey={from.owner_key} />）
            </Fragment>
          ))}
        </p>
      )}
      {template && (
        <p className="quiet-note ws-template-line">
          依版型：<Link to={`/templates/${template.id}`}>{template.title.trim() || "未命名的版型"}</Link>{" "}
          第 {template.version_no} 版
        </p>
      )}
    </>
  );
}

/** Whether `WorksheetSource` has anything to say. */
export const hasWorksheetSource = (state: Pick<WorksheetState, "remixed_from" | "composed_from" | "template">) =>
  state.remixed_from !== null || state.composed_from.length > 0 || state.template !== null;
