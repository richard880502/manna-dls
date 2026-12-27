import { useId, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { ResearchStatement } from "../../api/types";
import { date } from "../../lib/time";
import { useLoad } from "../../lib/useLoad";
import { InlineConfirm } from "../InlineConfirm";
import { ErrorText, LoadError, Loading } from "../common";

const BODY_MAX = 10000;
const FIRST_QUESTION = "發布後，新老師註冊時和現有老師下次打開首頁時，都會被問一次是否同意。要發布嗎？";
const LATER_QUESTION = "發布後，之後回答的老師會看到這一版；已經回答的老師維持原本的決定。要發布嗎？";

/** How long the server will find the text: trimmed, counted by character. */
function Counter({ text, max }: { text: string; max: number }) {
  const length = [...text.trim()].length;
  return <p className={length > max ? "field-hint announcement-over" : "field-hint"}>{length}／{max}</p>;
}

/** 後台管理 → 設定: the 研究說明 teachers read before deciding about research use. */
export function ResearchStatements() {
  const ids = useId();
  const { data, error: loadError, reload } = useLoad(() => api.admin.researchStatements(), undefined, { keepPrevious: true });
  /** Null until the admin types: the box then shows the version published now. */
  const [typed, setTyped] = useState<string | null>(null);
  const [published, setPublished] = useState<ResearchStatement | null>(null);
  const [busy, setBusy] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  const [current, ...earlier] = data?.items ?? [];
  // The answer to a publication is newer than the list until the reload arrives.
  const latest = published && published.version_no > (current?.version_no ?? 0) ? published : current;
  const text = typed ?? latest?.body ?? "";
  const body = text.trim();
  const unusable = !body || [...body].length > BODY_MAX || body === latest?.body.trim();

  async function publish() {
    setBusy(true);
    setFormError(null);
    setPublished(null);
    try {
      setPublished(await api.admin.publishResearchStatement(body));
      setTyped(null);
    } catch (err) {
      setFormError(errorMessage(err));
    } finally {
      setBusy(false);
      reload();
    }
  }

  return (
    <section className="panel-card" aria-labelledby={`${ids}-heading`}>
      <h2 id={`${ids}-heading`}>研究說明</h2>
      <p className="field-hint">
        老師決定要不要把資料用於研究之前，會先看到這份說明。請貼上倫理審查核准的文字，寫明研究目的、資料範圍、保存期限、聯絡方式和怎麼撤回。
      </p>
      {loadError && <LoadError message={loadError} retry={reload} />}
      {!data && !loadError && <Loading />}
      {data && (current ? (
        <p className="field-hint">
          目前是第 {current.version_no} 版，{date(current.published_at)} 發布。同意 {data.counts.agreed} 人、不同意{" "}
          {data.counts.declined} 人、還沒回答 {data.counts.pending} 人。研究匯出只含同意的老師。
        </p>
      ) : (
        <p className="field-hint">還沒有發布。發布之前，不會問老師要不要同意，研究匯出也照舊。</p>
      ))}
      <form onSubmit={(event) => event.preventDefault()}>
        <label className="field-label" htmlFor={`${ids}-body`}>內容</label>
        <textarea id={`${ids}-body`} rows={12} value={text} onChange={(event) => setTyped(event.target.value)} />
        <Counter text={text} max={BODY_MAX} />
        <div className="button-row">
          <InlineConfirm
            variant="ghost"
            triggerLabel="發布"
            triggerClassName="primary-button"
            groupLabel="確認發布"
            question={latest ? LATER_QUESTION : FIRST_QUESTION}
            confirmLabel="確定發布"
            triggerDisabled={!data || busy || unusable}
            disabled={busy || unusable}
            closeOnConfirm
            onConfirm={() => void publish()}
          />
        </div>
        {published && <p role="status" className="field-hint">已發布第 {published.version_no} 版。</p>}
        <ErrorText message={formError} />
      </form>
      {earlier.length > 0 && (
        <details>
          <summary>先前的版本（{earlier.length}）</summary>
          {earlier.map((item) => (
            <div key={item.version_no}>
              <p className="field-hint">
                第 {item.version_no} 版，{date(item.published_at)} 發布（{item.published_by}）
              </p>
              <p className="announcement-text">{item.body}</p>
            </div>
          ))}
        </details>
      )}
    </section>
  );
}
