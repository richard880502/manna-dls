import { useState } from "react";
import { INSTALL_HINT_KEY, readFlag, writeStored } from "../../lib/storage";
import { installPlatform, isStandalone, useInstallPrompt } from "../../pwa/install";

/** One small line about 加入主畫面, on phones and tablets that are not running the installed app. */
export function InstallHint() {
  const offered = useInstallPrompt();
  const [dismissed, setDismissed] = useState(() => readFlag(INSTALL_HINT_KEY) === true);
  const platform = installPlatform();
  if (dismissed || !platform || isStandalone()) return null;
  const prompt = platform === "android" ? offered : null;

  return (
    <div className="install-hint">
      <p>
        {platform === "ios"
          ? "上課要像 app 一樣打開：在 Safari 按「分享」→「加入主畫面」。第一次從主畫面打開要再輸入一次邀請碼。"
          : prompt
            ? "上課要像 app 一樣打開，可以把 Manna 裝到主畫面。"
            : "上課要像 app 一樣打開：在 Chrome 右上角「⋮」選「加到主畫面」。"}
      </p>
      <div className="install-hint-actions">
        {prompt && (
          <button type="button" className="secondary-button small-button" onClick={() => void prompt()}>
            加到主畫面
          </button>
        )}
        <button
          type="button"
          className="text-link is-plain"
          onClick={() => {
            writeStored(INSTALL_HINT_KEY, "1");
            setDismissed(true);
          }}
        >
          不用提示
        </button>
      </div>
    </div>
  );
}
