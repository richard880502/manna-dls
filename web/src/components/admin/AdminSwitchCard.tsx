import { useEffect, useState } from "react";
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
}

function AdminSwitchCard({
  title, headingId, load, save, configKey, label, onTag, offTag, onLine, offLine, description, showLoading,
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
      {message && <Notice tone="success">{message}</Notice>}
      <ErrorText message={error ?? loadError} />
    </section>
  );
}

const loadRoutes = async () => (await api.admin.getSettings()).route_choice_enabled;
const saveRoutes = async (value: boolean) => (await api.admin.updateSettings({ route_choice_enabled: value })).route_choice_enabled;
const loadCommunity = async () => (await api.communitySettings()).enabled;
const saveCommunity = async (value: boolean) => (await api.saveCommunitySettings(value)).enabled;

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
    />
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
      onLine="已開放社群：老師的側邊欄會出現「社群」，可以自己決定要不要分享學習單。"
      offLine="已關閉社群：側邊欄的「社群」和所有分享都看不到了。老師分享的設定會保留，再開啟就會回來。"
      description="預設關閉。開啟後老師可以自己選擇分享學習單，其他老師可以瀏覽、收藏，或拿來改成自己的副本。分享的人只顯示老師自己選的研究代號或「一位老師」；每次分享、取消、瀏覽、收藏和改編都會記錄（只記編號，不記內容）。"
    />
  );
}
