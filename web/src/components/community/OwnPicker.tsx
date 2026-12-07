import { useEffect, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { CommunityMine, CommunityPreviewBlock } from "../../api/types";
import { Dialog } from "../Dialog";
import { ErrorText, Loading } from "../common";
import { BlockPicker } from "./BlockPicker";

/**
 * 「挑大題」 from the teacher's own worksheet, shared or not: its blocks are those of its student
 * sheet (what prints), the same list the preview of a shared one offers.
 */
export function OwnPicker({ item, onClose }: { item: CommunityMine; onClose: () => void }) {
  const [blocks, setBlocks] = useState<CommunityPreviewBlock[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    api
      .worksheetSheet(item.id, "student")
      .then((sheet) => {
        if (alive) setBlocks(sheet.blocks.map((b) => ({ id: b.id, label: b.label, title: b.title })));
      })
      .catch((err: unknown) => {
        if (alive) setError(errorMessage(err));
      });
    return () => {
      alive = false;
    };
  }, [item.id]);

  return (
    <Dialog title={`挑大題：${item.title || "未命名的學習單"}`} onClose={onClose}>
      <div className="com-basket-dialog">
        <p className="field-hint">這是你自己的學習單，不用分享也可以挑；你寫的教師備註會跟著大題一起搬過去。</p>
        <ErrorText message={error} />
        {blocks === null && !error && <Loading />}
        {blocks !== null && blocks.length === 0 && <p className="field-hint">這份學習單還沒有可以挑的大題。</p>}
        {blocks !== null && (
          <BlockPicker
            worksheetId={item.id}
            title={item.title}
            ownerName="你自己"
            ownerKey={null}
            levels={item.levels}
            blocks={blocks}
          />
        )}
        <div className="button-row">
          <button type="button" className="primary-button" onClick={onClose}>
            完成
          </button>
        </div>
      </div>
    </Dialog>
  );
}
