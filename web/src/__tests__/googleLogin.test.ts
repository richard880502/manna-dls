import { describe, expect, it } from "vitest";
import { googleErrorMessage, googleStartUrl, isOwnPage, safeNext } from "../lib/googleLogin";

describe("Google sign-in helpers", () => {
  it("keeps next on this site, like the server", () => {
    expect(safeNext("/units/3?tab=core")).toBe("/units/3?tab=core");
    expect(safeNext("/dashboard")).toBe("/dashboard");
    for (const bad of [null, undefined, "", "units", "//evil.example", "/\\evil.example", "https://evil.example", "/a\nb"]) {
      expect(safeNext(bad)).toBe("/");
    }
    expect(safeNext(`/${"a".repeat(2000)}`)).toBe("/");
    // The login pages would only send a signed-in browser on (and the ticket works once).
    expect(safeNext("/login/google?next=%2F")).toBe("/");
    expect(safeNext("/login")).toBe("/");
    expect(safeNext("/loginhelp")).toBe("/loginhelp");
  });

  it("builds the start URL and knows the dashboard is its own page", () => {
    expect(googleStartUrl()).toBe("/api/auth/google/start");
    expect(googleStartUrl("/units/3?tab=core")).toBe("/api/auth/google/start?next=%2Funits%2F3%3Ftab%3Dcore");
    expect(googleStartUrl("//evil.example")).toBe("/api/auth/google/start");
    expect(isOwnPage("/dashboard")).toBe(true);
    expect(isOwnPage("/dashboard?x=1")).toBe(true);
    expect(isOwnPage("/dashboards")).toBe(false);
    expect(isOwnPage("/classes")).toBe(false);
  });

  it("explains every error code the API sends back", () => {
    for (const code of [
      "unavailable", "cancelled", "state", "google_unavailable", "token", "email_unverified", "disabled",
      "registration_closed", "server",
    ]) {
      expect(googleErrorMessage(code)).toBeTruthy();
    }
    expect(googleErrorMessage("something-new")).toBe("Google 登入沒有完成，請再試一次。");
    expect(googleErrorMessage(null)).toBeNull();
  });
});
