import { Fragment } from "react";
import { Link } from "react-router";
import type { CommunityRemixSource, WorksheetState } from "../../api/types";
import { OwnerName } from "../community/OwnerName";

const sheetName = (title: string) => title.trim() || "未命名的學習單";

/** 「，採用時是第 3 版」, after the owner's name; a copy made before this was kept says nothing. */
export const adoptedVersion = (from: CommunityRemixSource | undefined) =>
  from?.version_no ? `，採用時是第 ${from.version_no} 版` : "";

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
          <OwnerName name={remixed.owner_name} ownerKey={remixed.owner_key} />
          {adoptedVersion(remixed)}）
        </p>
      )}
      {composed.length > 0 && (
        <p className="quiet-note ws-remix-line">
          改編自
          {composed.map((from, i) => (
            <Fragment key={from.id}>
              {i > 0 && "、"}「{sheetName(from.title)}」（
              <OwnerName name={from.owner_name} ownerKey={from.owner_key} />
              {adoptedVersion(from)}）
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
