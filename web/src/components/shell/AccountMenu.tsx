import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { Link } from "react-router";
import { errorMessage } from "../../api/client";
import { useApp } from "../../context/AppContext";
import { can } from "../../lib/permissions";
import { ErrorText } from "../common";
import { Icon } from "../Icon";
import { usePopover } from "../Popover";

/** The longest 稱呼 (the server's rule). */
export const DISPLAY_NAME_MAX = 20;

/** What the teacher is called on screen: her 稱呼, else her research id. */
export const shownName = (t: { display_name?: string | null; research_id: string }) => t.display_name?.trim() || t.research_id;

/** The avatar's letter: the first character of the shown name. */
export const avatarInitial = (t: { display_name?: string | null; research_id: string }) =>
  [...shownName(t)][0] ?? "";

/** 設定稱呼: a small inline form in the menu. */
function NameForm({ initial, onDone }: { initial: string; onDone: () => void }) {
  const { setDisplayName } = useApp();
  const id = useId();
  const [value, setValue] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);

  async function save(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    const name = value.trim();
    // Counted in characters, as the server counts them (not UTF-16 units).
    if ([...name].length > DISPLAY_NAME_MAX) {
      setError(`稱呼最多 ${DISPLAY_NAME_MAX} 個字。`);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await setDisplayName(name || null);
      onDone();
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  return (
    <form className="account-name-form" onSubmit={(event) => void save(event)}>
      <label htmlFor={`${id}-name`}>稱呼</label>
      <input
        id={`${id}-name`}
        ref={input}
        value={value}
        placeholder="例如：林老師"
        aria-describedby={`${id}-hint`}
        disabled={busy}
        onChange={(event) => setValue(event.target.value)}
      />
      <p className="quiet-note" id={`${id}-hint`}>
        只有你看得到，首頁會這樣叫你。留空就清掉。
      </p>
      <ErrorText message={error} />
      <div className="account-name-actions">
        <button type="submit" className="primary-button is-small" disabled={busy}>
          儲存
        </button>
        <button type="button" className="secondary-button is-small" disabled={busy} onClick={onDone}>
          取消
        </button>
      </div>
    </form>
  );
}

/**
 * The avatar at the right of the top bar: opens the account menu with 設定稱呼, the 管理 pages the
 * account may use, and 登出.
 */
export function AccountMenu() {
  const { teacher, logout } = useApp();
  const menu = usePopover();
  const { triggerRef, rootRef } = menu;
  const panelId = useId();
  const [editing, setEditing] = useState(false);
  // Closing the 稱呼 form (saved or cancelled) hands focus back to the button that opened it.
  const [backTick, setBackTick] = useState(0);
  const editRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (backTick > 0) editRef.current?.focus();
  }, [backTick]);
  if (!teacher) return null;
  const canKnowledge = can(teacher, "manage_knowledge");
  const canAdminister = can(teacher, "administer");
  const named = Boolean(teacher.display_name?.trim());
  const close = () => {
    setEditing(false);
    menu.close();
  };

  return (
    <div className="account" ref={rootRef} onBlur={menu.onBlur}>
      <button
        type="button"
        ref={triggerRef}
        className="account-trigger"
        aria-expanded={menu.open}
        aria-controls={panelId}
        aria-label={`帳號選單：${shownName(teacher)}`}
        onClick={() => {
          setEditing(false);
          menu.toggle();
        }}
      >
        <span className="account-avatar" aria-hidden="true">
          {avatarInitial(teacher)}
        </span>
        <span className="account-name" aria-hidden="true">
          {shownName(teacher)}
        </span>
        <Icon name="chevron" className="account-chevron" />
      </button>
      {menu.open && (
        <div className="account-panel" id={panelId}>
          <p className="account-who">
            <span className="account-who-name">{shownName(teacher)}</span>
            {named && <span className="account-who-id">{teacher.research_id}</span>}
          </p>
          {editing ? (
            <NameForm initial={teacher.display_name ?? ""} onDone={() => {
                setEditing(false);
                setBackTick((n) => n + 1);
              }}
            />
          ) : (
            <button type="button" ref={editRef} className="account-item" onClick={() => setEditing(true)}>
              <Icon name="edit" />
              {named ? "修改稱呼" : "設定稱呼"}
            </button>
          )}
          {(canKnowledge || canAdminister) && (
            <div className="account-section">
              <p className="account-heading" id={`${panelId}-admin`}>
                管理
              </p>
              <ul aria-labelledby={`${panelId}-admin`}>
                {canKnowledge && (
                  <li>
                    <Link className="account-item" to="/knowledge" onClick={close}>
                      <Icon name="knowledge" />
                      知識庫
                    </Link>
                  </li>
                )}
                {canKnowledge && (
                  <li>
                    <Link className="account-item" to="/admin/library" onClick={close}>
                      <Icon name="sheets" />
                      教材與範本管理
                    </Link>
                  </li>
                )}
                {canAdminister && (
                  <li>
                    <Link className="account-item" to="/admin" onClick={close}>
                      <Icon name="admin" />
                      後台管理
                    </Link>
                  </li>
                )}
                {canAdminister && (
                  <li>
                    <a className="account-item" href="/dashboard">
                      <Icon name="chart" />
                      研究儀表板
                    </a>
                  </li>
                )}
              </ul>
            </div>
          )}
          <div className="account-section">
            <button type="button" className="account-item" onClick={() => void logout()}>
              <Icon name="logout" />
              登出
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
