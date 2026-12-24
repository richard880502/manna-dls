import { api } from "../../api/client";
import { ConfirmDeleteDialog } from "../ConfirmDeleteDialog";
import { deleteConsequences } from "./MaterialLibrary";
import { materialTitle } from "../../lib/materials";

/**
 * 永久刪除 one of the teacher's materials (我的教材, and 我的範本's 沒有範本在用的原檔): said in full
 * (what goes with it) before anything is sent.
 */
export function DeleteMaterialDialog({
  card,
  returnFocus,
  onDone,
  onClose,
}: {
  card: { id: number; title: string };
  returnFocus: () => HTMLElement | null;
  onDone: () => void;
  onClose: () => void;
}) {
  return (
    <ConfirmDeleteDialog
      title={`永久刪除「${materialTitle(card)}」？`}
      returnFocus={returnFocus}
      onClose={onClose}
      showFinalWarning={false}
      preview={{
        key: card.id,
        load: () => api.getLibraryMaterial(card.id),
        describe: (detail) => <p>{deleteConsequences(detail)}</p>,
      }}
      note="刪除後無法復原：原檔、擷取的文字與段落和你的註記都會永久刪除。"
      remove={async () => {
        await api.deleteLibraryMaterial(card.id);
        onDone();
      }}
    />
  );
}
