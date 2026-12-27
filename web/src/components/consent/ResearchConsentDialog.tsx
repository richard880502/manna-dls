import { api } from "../../api/client";
import type { ResearchStatement } from "../../api/types";
import { useAction } from "../../lib/useAction";
import { ErrorText } from "../common";
import { Dialog } from "../Dialog";

/** Asks a teacher who has not answered yet (#710). Neither answer stands out; closing it is not one. */
export function ResearchConsentDialog({ statement, onClose }: { statement: ResearchStatement; onClose: () => void }) {
  const { busy, error, run } = useAction();

  async function decide(agreed: boolean) {
    const result = await run(() =>
      api.decideResearchConsent({ agreed, version_no: statement.version_no, source: "prompt" }),
    );
    if (result.ok) onClose();
  }

  return (
    <Dialog
      title="研究資料使用"
      className="announcement-dialog"
      initialFocus=".consent-question"
      onClose={onClose}
      busy={busy}
    >
      <p className="consent-question" tabIndex={-1}>
        你願意讓我們把你在平台上的使用紀錄用於研究嗎？同意或不同意都可以，不影響你使用 Manna。
      </p>
      {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- a long text scrolls in its own box, also by keyboard */}
      <div className="consent-statement" tabIndex={0} role="region" aria-label="研究說明">
        {statement.body}
      </div>
      <p className="field-hint">之後可以在「個人設定」更改。</p>
      <ErrorText message={error} />
      <div className="button-row">
        <button type="button" className="secondary-button" disabled={busy} onClick={() => void decide(true)}>
          同意
        </button>
        <button type="button" className="secondary-button" disabled={busy} onClick={() => void decide(false)}>
          不同意
        </button>
        <button type="button" className="ghost-button" disabled={busy} onClick={onClose}>
          之後再說
        </button>
      </div>
    </Dialog>
  );
}
