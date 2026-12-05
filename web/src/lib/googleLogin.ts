/**
 * Google sign-in in the browser (docs/API.md「Google 登入」). The browser goes to the API, which
 * sends it to Google and back to `/login/google?next=…`; failures come back as
 * `/login?error=<code>`.
 */

/**
 * Same rule as the server: only a path on this site, anything else is the home page. The login
 * pages themselves also mean the home page (signed in, they would only send the browser on).
 */
export function safeNext(raw: string | null | undefined): string {
  if (
    !raw ||
    !raw.startsWith("/") ||
    raw.startsWith("//") ||
    /^\/login(?:[/?#]|$)/.test(raw) ||
    raw.includes("\\") ||
    [...raw].some((c) => c.charCodeAt(0) < 32 || c.charCodeAt(0) === 127) ||
    raw.length > 1024
  ) {
    return "/";
  }
  return raw;
}

/** Where 「使用 Google 帳戶繼續」 goes (a full page load, not a fetch). */
export function googleStartUrl(next = "/"): string {
  const target = safeNext(next);
  return target === "/" ? "/api/auth/google/start" : `/api/auth/google/start?next=${encodeURIComponent(target)}`;
}

/** The research dashboard is its own page, not a route of this app. */
export function isOwnPage(next: string): boolean {
  return /^\/dashboard(?:[/?#]|$)/.test(next);
}

/** What the login page says for each `?error=` the API sends back. */
export const GOOGLE_ERRORS: Record<string, string> = {
  unavailable: "目前還不能用 Google 登入，請稍後再試或聯絡計畫團隊。",
  cancelled: "已取消 Google 登入。",
  state: "登入頁面已經過期，請再按一次「使用 Google 帳戶繼續」。",
  google_unavailable: "暫時連不上 Google，請稍後再試。",
  token: "Google 登入沒有完成，請再試一次。",
  email_unverified: "這個 Google 帳戶的 Email 還沒有驗證，請先到 Google 完成驗證，或改用其他帳戶。",
  disabled: "這個帳號已停用，請聯絡計畫團隊。",
  registration_closed: "目前不開放註冊，請聯絡計畫團隊。",
  server: "伺服器發生錯誤，請稍後再試。",
};

export function googleErrorMessage(code: string | null): string | null {
  if (!code) return null;
  return GOOGLE_ERRORS[code] ?? "Google 登入沒有完成，請再試一次。";
}
