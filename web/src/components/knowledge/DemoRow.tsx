import { useState } from "react";
import { api,errorMessage } from "../../api/client";
import type {
  KnowledgeSummary,
  RetireDemoResult
} from "../../api/types";
import { ErrorText,Notice } from "../common";
import { categoryLabel } from "./knowledgeLabels";
import { count } from "./knowledgeLabels";

export function DemoRow({ summary, onChanged }: { summary: KnowledgeSummary; onChanged: () => void }) {
  const [preview, setPreview] = useState<RetireDemoResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<number | null>(null);
  const active = summary.knowledge.demo_active;
  if (active === 0 && done === null) return null;

  async function run(dryRun: boolean) {
    setBusy(true);
    setError(null);
    try {
      const res = await api.knowledge.retireDemo(dryRun);
      if (dryRun) {
        setPreview(res);
      } else {
        setPreview(null);
        setDone(res.retired);
        onChanged();
      }
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <li className="row">
      <div>
        <h3>示範條目</h3>
        <p className="meta">
          {active > 0
            ? "系統內建的示範內容，不是官方來源。正式條目匯入後不會自動停用。"
            : "示範條目都已停用。"}
        </p>
      </div>
      <p className="side">
        <span>{count(active)} 條使用中</span>
        {active > 0 && !preview && (
          <button type="button" className="text-link" disabled={busy} onClick={() => void run(true)}>
            停用示範條目
          </button>
        )}
      </p>
      {preview && (
        <div className="row-more">
          <Notice tone="warn">
            將停用 {count(preview.demo_active)} 條示範條目（
            {Object.entries(preview.demo_by_category)
              .map(([c, n]) => `${categoryLabel(c)} ${n}`)
              .join("、")}
            ）；條目會保留在資料庫，只是不再被引用。
            {preview.real_active === 0 && " 目前還沒有正式條目，請先匯入正式條目再停用。"}
            {preview.categories_left_empty.length > 0 &&
              ` 停用後，${preview.categories_left_empty.map(categoryLabel).join("、")}類別將沒有任何條目，教案建議只會引用其他類別。`}
          </Notice>
          <div className="button-row">
            <button
              type="button"
              className="secondary-button"
              disabled={busy || preview.real_active === 0}
              onClick={() => void run(false)}
            >
              {busy ? "停用中…" : "確認停用"}
            </button>
            <button type="button" className="text-link is-plain" disabled={busy} onClick={() => setPreview(null)}>
              取消
            </button>
          </div>
        </div>
      )}
      {done !== null && (
        <div className="row-more">
          <Notice tone="success">已停用 {count(done)} 條示範條目。</Notice>
        </div>
      )}
      {error && (
        <div className="row-more">
          <ErrorText message={error} />
        </div>
      )}
    </li>
  );
}
