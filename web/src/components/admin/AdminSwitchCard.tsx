import { useEffect, useState, type ReactNode } from "react";
import { api, errorMessage } from "../../api/client";
import { useApp } from "../../context/AppContext";
import { useAction } from "../../lib/useAction";
import { ErrorText, Loading, Notice } from "../common";

interface SwitchProps {
  title: string;
  headingId: string;
  load: () => Promise<boolean>;
  save: (enabled: boolean) => Promise<boolean>;
  configKey: "community_enabled" | "route_choice_enabled";
  label: string;
  onTag: string;
  offTag: string;
  onLine: string;
  offLine: string;
  description: string;
  showLoading?: boolean;
  /** More of the same card (a second switch). */
  children?: ReactNode;
}

function AdminSwitchCard({
  title, headingId, load, save, configKey, label, onTag, offTag, onLine, offLine, description, showLoading, children,
}: SwitchProps) {
  const { patchConfig } = useApp();
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const { busy, error, run } = useAction();

  useEffect(() => {
    let current = true;
    load().then((value) => {
      if (current) setEnabled(value);
    }).catch((err: unknown) => {
      if (current) setLoadError(errorMessage(err));
    });
    return () => { current = false; };
  }, [load]);

  async function toggle(next: boolean) {
    const result = await run(() => save(next), { onStart: () => setMessage(null) });
    if (!result.ok) return;
    setEnabled(result.value);
    patchConfig({ [configKey]: result.value });
    setMessage(result.value ? onLine : offLine);
  }

  const community = configKey === "community_enabled";
  return (
    <section className="panel-card admin-settings" aria-labelledby={headingId}>
      <div className="card-heading">
        <h2 id={headingId}>{title}</h2>
        {enabled !== null && <span className="soft-tag">{enabled ? onTag : offTag}</span>}
      </div>
      {showLoading && enabled === null && !loadError && <Loading />}
      {community && <p>{description}</p>}
      {enabled !== null && (
        <label className={community ? "check-row" : "check-row admin-toggle"}>
          <input type="checkbox" checked={enabled} disabled={busy} onChange={(e) => void toggle(e.target.checked)} />
          {label}
        </label>
      )}
      {!community && <p className="field-hint">{description}</p>}
      {children}
      {message && <Notice tone="success">{message}</Notice>}
      <ErrorText message={error ?? loadError} />
    </section>
  );
}

const loadRoutes = async () => (await api.admin.getSettings()).route_choice_enabled;
const saveRoutes = async (value: boolean) => (await api.admin.updateSettings({ route_choice_enabled: value })).route_choice_enabled;
const loadCommunity = async () => (await api.communitySettings()).enabled;
const saveCommunity = async (value: boolean) => (await api.saveCommunitySettings({ enabled: value })).enabled;

/**
 * 開放註冊 (issue #267): any Google account may create its own account. Shown only when the server
 * reports the setting (an older server has none).
 */
function RegistrationSwitch() {
  const [open, setOpen] = useState<boolean | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const { busy, error, run } = useAction();

  useEffect(() => {
    let current = true;
    api.admin.getSettings().then((value) => {
      if (current && value.registration_open !== undefined) setOpen(value.registration_open);
    }).catch(() => undefined);
    return () => { current = false; };
  }, []);

  async function toggle(next: boolean) {
    const result = await run(() => api.admin.updateSettings({ registration_open: next }), { onStart: () => setMessage(null) });
    if (!result.ok) return;
    const value = result.value.registration_open === true;
    setOpen(value);
    setMessage(value
      ? "已開放註冊：任何 Google 帳戶第一次登入時都可以自己建立帳號。"
      : "已關閉註冊：只有已經有帳號、或你在「帳號」指定了 Email 的老師能登入。");
  }

  if (open === null) return null;
  return (
    <div className="admin-subswitch">
      <label className="check-row">
        <input type="checkbox" checked={open} disabled={busy} onChange={(e) => void toggle(e.target.checked)} />
        開放註冊（用 Google 帳戶自己建立帳號）
      </label>
      <p className="field-hint">
        平常是開啟的：老師第一次用 Google 登入就能自己註冊，研究編號自動產生。關閉後只有已經有帳號、或你在「帳號」指定了 Email 的老師能登入，已註冊的帳號不受影響。開放註冊後任何人都能使用 AI 功能；被濫用時先關掉這裡，再到「帳號」停用帳號。
      </p>
      {message && <Notice tone="success">{message}</Notice>}
      <ErrorText message={error} />
    </div>
  );
}

export function PlatformSettings() {
  return (
    <AdminSwitchCard
      title="平台設定"
      headingId="settings-heading"
      load={loadRoutes}
      save={saveRoutes}
      configKey="route_choice_enabled"
      label="允許教師自選備課菜單（目標／教材／學生／活動優先）"
      onTag="自選備課菜單：開放"
      offTag="固定順序"
      onLine="已開放：教師可以自選四種備課菜單。"
      offLine="已關閉：所有單元改用固定的「目標優先」順序，偏好仍會調整預設展開的輔助。"
      description="關閉後，所有單元使用固定的「目標優先」順序，適合需要一致介入的研究；已建立單元的資料不受影響。"
      showLoading
    >
      <RegistrationSwitch />
    </AdminSwitchCard>
  );
}

/**
 * The second switch of the 社群 card: 說明文字、連結、圖片 and resources that are not worksheets.
 * It only shows when the server reports it (an older server has no such setting).
 */
function ResourcesSwitch() {
  const { patchConfig } = useApp();
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const { busy, error, run } = useAction();

  useEffect(() => {
    let current = true;
    api.communitySettings().then((value) => {
      if (current && value.resources_enabled !== undefined) setEnabled(value.resources_enabled);
    }).catch(() => undefined);
    return () => { current = false; };
  }, []);

  async function toggle(next: boolean) {
    const result = await run(() => api.saveCommunitySettings({ resources_enabled: next }), { onStart: () => setMessage(null) });
    if (!result.ok) return;
    const value = result.value.resources_enabled === true;
    setEnabled(value);
    patchConfig({ community_resources_enabled: value });
    setMessage(value ? "已開放說明文字與資源分享。" : "已關閉說明文字與資源分享：老師不能再寫說明、附連結與圖片，也看不到資源分享；已經寫的內容不會刪除。");
  }

  if (enabled === null) return null;
  return (
    <div className="admin-subswitch">
      <label className="check-row">
        <input type="checkbox" checked={enabled} disabled={busy} onChange={(e) => void toggle(e.target.checked)} />
        說明文字與資源分享
      </label>
      <p className="field-hint">
        平常是開啟的：老師分享時可以寫說明、附連結與圖片，也可以分享學習單以外的資源（影片、文章、圖片）。這些都是老師自己寫的文字，所有老師都看得到，你可以在下方「社群貼文」隱藏不適合的內容。關閉後老師就不能再寫說明、附連結與圖片，也看不到資源分享；已經寫的內容不會刪除，再開啟就會回來。
      </p>
      {message && <Notice tone="success">{message}</Notice>}
      <ErrorText message={error} />
    </div>
  );
}

export function CommunitySettings() {
  return (
    <AdminSwitchCard
      title="社群"
      headingId="community-settings-heading"
      load={loadCommunity}
      save={saveCommunity}
      configKey="community_enabled"
      label="開放老師在社群分享、瀏覽和改編學習單"
      onTag="開啟"
      offTag="關閉"
      onLine="已開放社群：老師的側邊欄會出現「社群分享」，可以自己決定要不要分享學習單。"
      offLine="已關閉社群：側邊欄的「社群分享」和所有分享都看不到了。老師分享的設定會保留，再開啟就會回來。"
      description="預設關閉。開啟後老師可以自己選擇分享學習單，其他老師可以瀏覽、收藏，或拿來改成自己的副本。分享的人只顯示老師自己選的研究代號或「一位老師」；每次分享、取消、瀏覽、收藏和改編都會記錄（只記編號，不記內容）。"
    >
      <ResourcesSwitch />
    </AdminSwitchCard>
  );
}
