import type { MyResearchConsent, ResearchConsentDecision, ResearchStatement } from "./types";
import { get, put, request } from "./http";

export const researchConsentApi = {
  /** The 研究說明 published now (no sign-in needed). */
  researchStatement: () =>
    request<{ statement: ResearchStatement | null }>("GET", "/research-statement", { token: null, skipAuthHandler: true }),
  myResearchConsent: () => get<MyResearchConsent>("/me/research-consent"),
  decideResearchConsent: (decision: ResearchConsentDecision & { source: "prompt" | "settings" }) =>
    put<MyResearchConsent>("/me/research-consent", decision),
};
