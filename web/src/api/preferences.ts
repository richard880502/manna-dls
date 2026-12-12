import type { PreferenceQuestionsResponse, Preferences, SavePreferencesRequest } from "./types";
import { get, put } from "./http";

export const preferencesApi = {
  preferenceQuestions: () => get<PreferenceQuestionsResponse>("/preferences/questions"),
  /** null＝尚未做初次設定 */
  myPreferences: () => get<Preferences | null>("/me/preferences"),
  savePreferences: (body: SavePreferencesRequest) => put<Preferences>("/me/preferences", body),
};
