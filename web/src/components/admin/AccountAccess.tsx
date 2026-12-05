import { useState, type FormEvent } from "react";
import { api } from "../../api/client";
import type { Account } from "../../api/types";
import { useAction } from "../../lib/useAction";
import { ErrorText, Notice } from "../common";

/** One line about the account's Google sign-in, for the PI only (the Email is decrypted for them). */
export function GoogleStatus({ account }: { account: Account }) {
  if (account.google_linked === undefined) return null;
  let text: string;
  if (account.google_linked) text = `Google：${account.email ?? "已綁定（伺服器讀不出 Email）"}`;
  else if (account.assigned_email) text = `已指定 ${account.assigned_email}，等對方第一次用 Google 登入`;
  else text = "尚未綁定 Google";
  return <p className="meta account-google">{text}</p>;
}

type Mode = "assign" | "unbind" | "disable" | null;

/**
 * 指定 Google Email、解除綁定、停用／恢復 for one account (docs/API.md「Google 綁定與停用」).
 * Nothing here for one's own account except assigning an Email (unbinding or disabling oneself
 * would lock the PI out; the server refuses both).
 */
export function AccountAccess({ account, onSaved }: { account: Account; onSaved: (account: Account) => void }) {
  const [mode, setMode] = useState<Mode>(null);
  const [email, setEmail] = useState("");
  const [done, setDone] = useState<string | null>(null);
  const { busy, error, run } = useAction();
  if (account.google_linked === undefined) return null;
  const id = account.research_id;

  function open(next: Mode) {
    setDone(null);
    setMode(mode === next ? null : next);
    if (next === "assign") setEmail(account.assigned_email ?? "");
  }

  async function save(work: () => Promise<Account>, message: (saved: Account) => string) {
    const result = await run(work, { onStart: () => setDone(null) });
    if (!result.ok) return;
    onSaved(result.value);
    setMode(null);
    setDone(message(result.value));
  }

  function assign(event: FormEvent) {
    event.preventDefault();
    const value = email.trim();
    if (!value) return;
    void save(
      () => api.admin.assignGoogleEmail(account.id, value),
      (saved) => `已指定 ${saved.assigned_email ?? value}：對方第一次用這個 Google 帳戶登入時，就會進到 ${id}。`,
    );
  }

  return (
    <div className="row-more account-access">
      <div className="button-row">
        {!account.google_linked && (
          <button type="button" className="text-link is-plain" disabled={busy} aria-expanded={mode === "assign"}
            onClick={() => open("assign")}>
            {account.assigned_email ? "改指定的 Email" : "指定 Google Email"}
          </button>
        )}
        {(account.google_linked || account.assigned_email) && !account.is_self && (
          <button type="button" className="text-link is-plain" disabled={busy} aria-expanded={mode === "unbind"}
            onClick={() => open("unbind")}>
            {account.google_linked ? "解除綁定" : "取消指定"}
          </button>
        )}
        {!account.is_self && (account.disabled ? (
          <button type="button" className="text-link is-plain" disabled={busy}
            onClick={() => void save(
              () => api.admin.setAccountDisabled(account.id, false),
              () => `已恢復 ${id}，對方可以再登入。`,
            )}>
            恢復帳號
          </button>
        ) : (
          <button type="button" className="text-link is-plain" disabled={busy} aria-expanded={mode === "disable"}
            onClick={() => open("disable")}>
            停用帳號
          </button>
        ))}
      </div>

      {mode === "assign" && (
        <form className="account-assign" onSubmit={assign}>
          <label className="field-label" htmlFor={`assign-${account.id}`}>
            {id} 的 Google Email
          </label>
          <p className="field-hint">
            這個 Email 的 Google 帳戶第一次登入時，會直接進到這個帳號，不會另外建立新帳號。用於現有帳號改用 Google，或老師換了 Google 帳戶。
          </p>
          <input id={`assign-${account.id}`} type="email" autoComplete="off" value={email} disabled={busy}
            onChange={(e) => setEmail(e.target.value)} />
          <div className="button-row">
            <button type="submit" className="primary-button" disabled={busy || !email.trim()}>
              {busy ? "指定中…" : "指定"}
            </button>
            <button type="button" className="text-link is-plain" disabled={busy} onClick={() => setMode(null)}>
              取消
            </button>
          </div>
        </form>
      )}

      {mode === "unbind" && (
        <div className="confirm-well is-info" role="alertdialog" aria-label={`確認解除 ${id} 的 Google 綁定`}>
          <p>
            <strong>
              {account.google_linked ? `解除 ${id} 的 Google 綁定？` : `取消指定給 ${id} 的 Email？`}
            </strong>
          </p>
          <p>
            {account.google_linked
              ? "對方會立刻被登出。之後要再指定一個 Email，對方才能用 Google 登入這個帳號。"
              : "那個 Email 的 Google 帳戶登入時，就不會進到這個帳號。"}
          </p>
          <div className="button-row">
            <button type="button" className="primary-button" disabled={busy}
              onClick={() => void save(
                () => api.admin.unbindGoogle(account.id),
                () => (account.google_linked ? `已解除 ${id} 的 Google 綁定。` : `已取消指定給 ${id} 的 Email。`),
              )}>
              {account.google_linked ? "確定解除" : "確定取消"}
            </button>
            <button type="button" className="text-link is-plain" disabled={busy} onClick={() => setMode(null)}>
              不要
            </button>
          </div>
        </div>
      )}

      {mode === "disable" && (
        <div className="confirm-well is-info" role="alertdialog" aria-label={`確認停用 ${id}`}>
          <p>
            <strong>停用 {id}？</strong>
          </p>
          <p>對方會立刻被登出，也不能再登入；帳號的內容會保留，之後可以恢復。</p>
          <div className="button-row">
            <button type="button" className="primary-button" disabled={busy}
              onClick={() => void save(
                () => api.admin.setAccountDisabled(account.id, true),
                () => `已停用 ${id}。`,
              )}>
              {busy ? "停用中…" : "確定停用"}
            </button>
            <button type="button" className="text-link is-plain" disabled={busy} onClick={() => setMode(null)}>
              不要
            </button>
          </div>
        </div>
      )}

      {done && <Notice tone="success">{done}</Notice>}
      <ErrorText message={error} />
    </div>
  );
}
