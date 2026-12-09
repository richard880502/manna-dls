import { useId, useState, type ChangeEvent, type ReactElement } from "react";
import { api, errorMessage } from "../../api/client";
import type { Avatar as AvatarData } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { ErrorText } from "../common";
import { Avatar } from "./Avatar";
import { AVATAR_PRESETS } from "./presets";

/**
 * 大頭貼 in 個人設定 and the welcome steps: pick a preset, upload a picture, or remove it. Saves at
 * once. `preview: false` leaves out the big picture when it is already shown beside the picker.
 */
export function AvatarPicker(props: { name: string; preview?: boolean }): ReactElement {
  const { name, preview = true } = props;
  const { teacher, refreshMe } = useApp();
  const fileInputId = useId();

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  // An upload wins: the server clears the preset when a picture is uploaded, and the reverse.
  const avatar: AvatarData | null = teacher?.avatar_image
    ? { image: teacher.avatar_image }
    : teacher?.avatar_preset
      ? { preset: teacher.avatar_preset }
      : null;
  const selectedPreset = avatar && "preset" in avatar ? avatar.preset : null;

  async function save(action: () => Promise<unknown>, doneMessage: string): Promise<void> {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      await action();
      await refreshMe();
      setStatus(doneMessage);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  function choosePreset(id: string): void {
    void save(() => api.setAvatarPreset(id), "已更新大頭貼。");
  }

  function removeAvatar(): void {
    void save(() => api.setAvatarPreset(null), "已移除大頭貼。");
  }

  function onUpload(event: ChangeEvent<HTMLInputElement>): void {
    const file = event.target.files?.[0];
    // Cleared first, so picking the same file again fires change again.
    event.target.value = "";
    if (!file) return;
    void save(() => api.uploadAvatar(file), "已更新大頭貼。");
  }

  return (
    <div className="avatar-picker">
      {preview && <Avatar name={name} avatar={avatar} source={{ kind: "me" }} size="xl" />}

      <fieldset className="avatar-presets" disabled={busy}>
        <legend>選一個圖案</legend>
        <div className="avatar-grid">
          {AVATAR_PRESETS.map((preset) => (
            <button
              key={preset.id}
              type="button"
              className="avatar-choice"
              aria-pressed={selectedPreset === preset.id}
              aria-label={preset.label}
              onClick={() => choosePreset(preset.id)}
            >
              <Avatar name={preset.label} avatar={{ preset: preset.id }} size="md" />
            </button>
          ))}
        </div>
      </fieldset>

      <div className="avatar-upload">
        <input
          id={fileInputId}
          className="sr-only"
          type="file"
          accept="image/png,image/jpeg,image/webp"
          disabled={busy}
          onChange={onUpload}
        />
        <label className="secondary-button" htmlFor={fileInputId}>
          上傳圖片
        </label>
        <p className="field-hint">PNG、JPEG 或 WebP，5 MB 以內；會裁成正方形。請不要放學生的照片。</p>
      </div>

      {avatar ? (
        <button type="button" className="text-link is-plain" disabled={busy} onClick={removeAvatar}>
          移除大頭貼
        </button>
      ) : null}

      {error ? <ErrorText message={error} /> : null}

      {/* Kept even when empty, so a screen reader hears the text when it arrives. */}
      <p className="field-hint avatar-status" role="status">
        {status ?? ""}
      </p>

      <p className="field-hint">
        大頭貼會顯示在你的名片和用公開名稱分享的作品旁；匿名分享的作品不會顯示。
      </p>
    </div>
  );
}
