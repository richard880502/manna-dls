import { useState,type ChangeEvent } from "react";
import { errorMessage } from "../../api/client";
import type {
  KnowledgeImportResult
} from "../../api/types";
import { ErrorText,Notice } from "../common";
import { count } from "./knowledgeLabels";

export function ImportSection({
  title,
  inputId,
  columns,
  groupLabel,
  upload,
  active,
  onPreview,
  onCancel,
  onImported,
}: {
  title: string;
  inputId: string;
  columns: string;
  groupLabel: (key: string) => string;
  upload: (csv: string, dryRun: boolean) => Promise<KnowledgeImportResult>;
  /** This import holds the page's pending confirmation. */
  active: boolean;
  onPreview: () => void;
  onCancel: () => void;
  onImported: () => void;
}) {
  const [file, setFile] = useState<File | null>(null);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<KnowledgeImportResult | null>(null);
  const [result, setResult] = useState<KnowledgeImportResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const shown = active ? preview : null;

  function onFile(e: ChangeEvent<HTMLInputElement>) {
    setFile(e.target.files?.[0] ?? null);
    setPreview(null);
    setResult(null);
    setError(null);
    if (active) onCancel();
  }

  async function run(dryRun: boolean) {
    if (!file) {
      setError("請先選擇 CSV 檔案。");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await upload(await file.text(), dryRun);
      if (dryRun) {
        setResult(null);
        setPreview(res);
        onPreview();
      } else {
        setPreview(null);
        setResult(res);
        onImported();
      }
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  const groups = (r: KnowledgeImportResult) =>
    Object.entries(r.by_track ?? r.by_level ?? {})
      .map(([k, n]) => `${groupLabel(k)} ${count(n)}`)
      .join("、");
  const nothingToDo = shown !== null && shown.inserted + shown.updated === 0;

  return (
    <section className="section" aria-labelledby={`${inputId}-heading`}>
      <h2 id={`${inputId}-heading`}>{title}</h2>
      <p className="quiet-note">
        CSV（UTF-8），欄位：<code className="kb-columns">{columns}</code>
      </p>
      <label className="field-label" htmlFor={inputId}>
        選擇 CSV 檔案
      </label>
      <input id={inputId} type="file" accept=".csv,text/csv" onChange={onFile} disabled={busy} />
      {!shown && (
        <div className="button-row">
          <button type="button" className="secondary-button" onClick={() => void run(true)} disabled={busy}>
            {busy ? "檢查中…" : "預覽"}
          </button>
        </div>
      )}
      {shown && (
        <>
          <Notice tone="info">
            預覽（尚未寫入）：檔案共 {count(shown.rows)} 列（{groups(shown)}）。新增 {count(shown.inserted)}、更新{" "}
            {count(shown.updated)}、不變 {count(shown.unchanged)}。
            {nothingToDo && " 檔案內容和目前資料相同，不需要匯入。"}
            <br />
            檔案 SHA-256：<code className="sha">{shown.sha256}</code>
          </Notice>
          <div className="button-row">
            {!nothingToDo && (
              <button type="button" className="primary-button" onClick={() => void run(false)} disabled={busy}>
                {busy ? "匯入中…" : "確認匯入"}
              </button>
            )}
            <button
              type="button"
              className="text-link is-plain"
              disabled={busy}
              onClick={() => {
                setPreview(null);
                onCancel();
              }}
            >
              {nothingToDo ? "關閉預覽" : "取消"}
            </button>
          </div>
        </>
      )}
      {result && (
        <Notice tone="success">
          已匯入：新增 {count(result.inserted)}、更新 {count(result.updated)}、不變 {count(result.unchanged)}。
          <br />
          檔案 SHA-256：<code className="sha">{result.sha256}</code>
        </Notice>
      )}
      <ErrorText message={error} />
    </section>
  );
}
