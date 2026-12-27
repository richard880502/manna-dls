import { useState } from "react";
import { api } from "../../api/client";
import type { MyResearchConsent } from "../../api/types";
import { useAction } from "../../lib/useAction";
import { date } from "../../lib/time";
import { ErrorText } from "../common";

export function ResearchConsentSection({
  consent,
  onChange,
}: {
  consent: MyResearchConsent;
  onChange: (next: MyResearchConsent) => void;
}) {
  const { busy, error, run } = useAction();
  const [updated, setUpdated] = useState(false);

  const statement = consent.statement;

  async function decide(agreed: boolean) {
    if (!statement) return;
    setUpdated(false);
    const result = await run(() =>
      api.decideResearchConsent({ agreed, version_no: statement.version_no, source: "settings" }),
    );
    if (result.ok) {
      setUpdated(true);
      onChange(result.value);
    }
  }

  let stateLine: string;
  if (consent.status === "agreed") {
    stateLine = `你同意把使用紀錄用於研究（${date(consent.decided_at)}，研究說明第 ${consent.version_no} 版）。`;
  } else if (consent.status === "declined") {
    stateLine = `你沒有同意把使用紀錄用於研究（${date(consent.decided_at)}，研究說明第 ${consent.version_no} 版）。`;
  } else {
    stateLine = "你還沒有回答要不要把使用紀錄用於研究。";
  }

  if (!statement) {
    return <p>{stateLine}</p>;
  }

  return (
    <>
      <p>{stateLine}</p>
      <p className="field-hint">同意或不同意都不影響你使用 Manna。撤回之後，新的研究匯出不會再包含你的資料。</p>
      <details>
        <summary>研究說明（第 {statement.version_no} 版）</summary>
        <div className="consent-statement">{statement.body}</div>
      </details>
      <div className="button-row">
        {consent.status === "agreed" ? (
          <button type="button" className="secondary-button" disabled={busy} onClick={() => void decide(false)}>
            撤回同意
          </button>
        ) : consent.status === "declined" ? (
          <button type="button" className="secondary-button" disabled={busy} onClick={() => void decide(true)}>
            改成同意
          </button>
        ) : (
          <>
            <button type="button" className="secondary-button" disabled={busy} onClick={() => void decide(true)}>
              同意
            </button>
            <button type="button" className="secondary-button" disabled={busy} onClick={() => void decide(false)}>
              不同意
            </button>
          </>
        )}
      </div>
      <ErrorText message={error} />
      {updated ? (
        <p role="status" className="field-hint">
          已更新。
        </p>
      ) : null}
    </>
  );
}
