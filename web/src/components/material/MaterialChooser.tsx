import { useState } from "react";
import type { Material, MaterialChoice, MaterialDetail, MaterialPurpose, PickedMaterial } from "../../api/types";
import { ocrBusyLine, ocrFailed, ocrFailedLine, ocrOpen } from "../../lib/ocr";
import { withTextOnly } from "../../lib/templates";
import { ErrorText, Loading } from "../common";
import { MaterialAddForm, MaterialPicker, useMaterialLibrary } from "./MaterialLibrary";
import { OcrFollow } from "./Ocr";

export type { MaterialChoice, MaterialWay, PickedMaterial } from "../../api/types";

export const NO_TEXT_LINE =
  "這份檔案讀不到文字（可能是掃描檔），Manna 沒辦法照它出題。請換一份，或改用貼上文字。";

/** The request fields for a choice: a library id, or pasted text; null while nothing is chosen. */
export function materialFields(
  choice: MaterialChoice,
): { material_id: number } | { material: { title: string; text: string } } | null {
  if (choice.way === "paste") {
    return choice.text.trim() ? { material: { title: choice.title.trim(), text: choice.text } } : null;
  }
  return choice.picked ? { material_id: choice.picked.id } : null;
}

/**
 * 上傳檔案 and 從教材庫選: both end with one library material that has text (also the home page's
 * attach dialogs). A scanned upload is read first (Manna's progress shows here) and taken once
 * its text is there; a worksheet sample is taken at once, since the server waits for it.
 */
export function LibraryStep({
  way,
  purpose,
  onPicked,
}: {
  way: "upload" | "library";
  /** An upload for a worksheet sample (`worksheet_sample`) stays out of 我的教材. */
  purpose?: MaterialPurpose;
  onPicked: (m: PickedMaterial) => void;
}) {
  const { library, error, reload } = useMaterialLibrary();
  const [problem, setProblem] = useState<string | null>(null);
  /** An upload whose text Manna is still reading (OCR). */
  const [reading, setReading] = useState<MaterialDetail | null>(null);

  function take(m: Pick<Material, "id" | "title" | "text_status" | "looks_like_worksheet" | "ocr"> & { paragraph_count?: number }) {
    // 照我的學習單做 waits for its sample's OCR on the server side.
    const waitsOnServer = purpose === "worksheet_sample" && ocrOpen(m.ocr);
    if (m.ocr && ocrOpen(m.ocr) && !waitsOnServer) {
      setProblem(ocrBusyLine(m.ocr));
      return;
    }
    if (m.text_status !== "ready" && !waitsOnServer) {
      setProblem(ocrFailed(m.ocr) && m.ocr ? ocrFailedLine(m.ocr) : NO_TEXT_LINE);
      return;
    }
    setProblem(null);
    onPicked({
      id: m.id,
      title: m.title,
      ...(m.looks_like_worksheet ? { looks_like_worksheet: true } : {}),
      ...(typeof m.paragraph_count === "number" ? { paragraph_count: m.paragraph_count } : {}),
    });
  }

  function added(m: MaterialDetail) {
    if ((ocrOpen(m.ocr) || ocrFailed(m.ocr)) && purpose !== "worksheet_sample") {
      setProblem(null);
      setReading(m);
      return;
    }
    take(m);
  }

  if (error) {
    return (
      <div>
        <ErrorText message={error} />
        <button type="button" className="text-link is-plain" onClick={reload}>
          再試一次
        </button>
      </div>
    );
  }
  if (!library) return <Loading />;
  if (reading) {
    return (
      <div className="ocr-upload">
        <p className="quiet-note">已上傳「{reading.title.trim() || "未命名教材"}」。文字辨識好就會放進來。</p>
        <OcrFollow
          material={reading}
          onDone={(m) => {
            setReading(null);
            take(m);
          }}
        />
        <button type="button" className="text-link is-plain" onClick={() => setReading(null)}>
          換一份
        </button>
      </div>
    );
  }
  return (
    <>
      {way === "upload" ? (
        <MaterialAddForm way="upload" library={library} purpose={purpose} onAdded={added} />
      ) : (
        <MaterialPicker library={withTextOnly(library)} currentId={null} busy={false} onPick={take} />
      )}
      <ErrorText message={problem} />
    </>
  );
}
