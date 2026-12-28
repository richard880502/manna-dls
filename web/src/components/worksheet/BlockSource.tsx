import type { WorksheetController } from "./useWorksheet";
import { OwnerName } from "../community/OwnerName";
import { adoptedVersion } from "./WorksheetSource";

/**
 * 「來源」 of a block of a composed worksheet, one quiet line under the block's heading. It is not
 * printed and not in the shared preview; the server leaves out a source that is no longer shared.
 */
export function BlockSource({ ws, blockId }: { ws: WorksheetController; blockId: string }) {
  const from = ws.state?.block_sources?.find((s) => s.block_id === blockId);
  if (!from) return null;
  // The version is kept with the worksheet's sources, not with each block.
  const source = ws.state?.composed_from.find((s) => s.id === from.id);
  const title = `「${from.title.trim() || "未命名的學習單"}」`;
  return (
    <p className="quiet-note ws-block-source" lang="zh-Hant">
      {from.is_mine ? (
        `來源：你的學習單${title}`
      ) : (
        <>
          來源：{title}（<OwnerName name={from.owner_name ?? "一位老師"} ownerKey={from.owner_key} />
          {adoptedVersion(source)}）
        </>
      )}
    </p>
  );
}
