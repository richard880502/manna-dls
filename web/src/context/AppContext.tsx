import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { ApiError, api, setUnauthorizedHandler, SESSION_EXPIRED_MESSAGE } from "../api/client";
import type { AppConfig, LoginResponse, Preferences, Teacher } from "../api/types";
import { isUnreachable, offlineConfig } from "../lib/offline";
import { clearToken, loadCurrentClass, loadTeacher, loadToken, saveCurrentClass, saveTeacher, saveToken } from "../lib/storage";

interface AppContextValue {
  config: AppConfig | null;
  /** AI is assumed available until /api/config says otherwise; the server still answers "disabled" if not. */
  aiEnabled: boolean;
  token: string | null;
  teacher: Teacher | null;
  /** `teacher` is the account remembered on this device: the server has not confirmed it yet. */
  teacherFromDevice: boolean;
  authChecked: boolean;
  authError: string | null;
  sessionNotice: string | null;
  /** Platform switch (主持人後台): teachers may pick a prep route. Off → fixed goal-first order. */
  routeChoiceEnabled: boolean;
  /** 社群 (the PI's switch, default off): the nav entry and everything about sharing only show when true. */
  communityEnabled: boolean;
  /** The second switch (說明、連結、圖片與資源分享): everything about posts shows only when true. */
  communityResourcesEnabled: boolean;
  /** Latest preferences version; null = none yet (or failed to load — see preferencesStatus). */
  preferences: Preferences | null;
  /** "loaded" with preferences === null means the first-use survey has not been done. */
  preferencesStatus: "idle" | "loading" | "loaded" | "error";
  setPreferences: (prefs: Preferences) => void;
  /**
   * 目前班級: the class the teacher is working in (set by entering a class, cleared by entering
   * the library). Pages only honour it when that class uses the unit on screen.
   */
  currentClassId: number | null;
  setCurrentClassId: (classId: number | null) => void;
  patchConfig: (change: Partial<AppConfig>) => void;
  /** 設定稱呼 (saves it on the server) and updates the signed-in account everywhere it shows. */
  setDisplayName: (name: string | null) => Promise<void>;
  /** 姓氏（#281）：存好後回傳伺服器整理過的姓氏。 */
  setPublicName: (publicName: string | null) => Promise<string | null>;
  /** Reads the signed-in teacher again (after her 大頭貼 changed). */
  refreshMe: () => Promise<void>;
  /** Keeps a session the server just created (Google sign-in or registration). */
  signIn: (session: LoginResponse) => void;
  logout: () => Promise<void>;
  retryAuth: () => void;
}

const AppContext = createContext<AppContextValue | null>(null);

export function AppProvider({ children }: { children: ReactNode }) {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [token, setToken] = useState<string | null>(() => loadToken());
  const [teacher, setTeacher] = useState<Teacher | null>(null);
  const [teacherFromDevice, setTeacherFromDevice] = useState(false);
  /** Counts the returns of the server after running on the device's copy: what failed then is read again. */
  const [reconnects, setReconnects] = useState(0);
  const [authChecked, setAuthChecked] = useState<boolean>(() => !loadToken());
  const [authError, setAuthError] = useState<string | null>(null);
  const [sessionNotice, setSessionNotice] = useState<string | null>(null);
  const [authAttempt, setAuthAttempt] = useState(0);
  const [preferences, setPreferencesState] = useState<Preferences | null>(null);
  /** Teacher id the preferences were fetched for (null = not fetched yet). */
  const [prefsFor, setPrefsFor] = useState<number | null>(null);
  const [prefsError, setPrefsError] = useState(false);
  const [currentClassId, setCurrentClassState] = useState<number | null>(() => loadCurrentClass());

  const setCurrentClassId = useCallback((classId: number | null) => {
    saveCurrentClass(classId);
    setCurrentClassState(classId);
  }, []);

  useEffect(() => {
    let alive = true;
    api
      .config()
      .then((c) => {
        if (alive) setConfig(c);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [reconnects]);

  const dropSession = useCallback((notice: string | null) => {
    clearToken();
    setToken(null);
    setTeacher(null);
    setTeacherFromDevice(false);
    setAuthChecked(true);
    setSessionNotice(notice);
    saveCurrentClass(null);
    setCurrentClassState(null);
  }, []);

  useEffect(() => {
    setUnauthorizedHandler(() => dropSession(SESSION_EXPIRED_MESSAGE));
    return () => setUnauthorizedHandler(null);
  }, [dropSession]);

  // Restore the teacher for a stored token.
  useEffect(() => {
    if (!token || teacher) return;
    let alive = true;
    // A weak or missing network must not keep her out of the lesson she is teaching: after a
    // failed or slow check, go on as the account remembered on this device. The server still
    // checks every request.
    const saved = loadTeacher();
    const useSaved = () => {
      if (!alive || !saved) return;
      setTeacher(saved);
      setTeacherFromDevice(true);
      setAuthChecked(true);
    };
    const slow = saved ? window.setTimeout(useSaved, offlineConfig.waitMs) : undefined;
    api
      .me()
      .then((t) => {
        if (!alive) return;
        saveTeacher(t);
        setTeacher(t);
        setAuthChecked(true);
      })
      .catch((err: unknown) => {
        if (!alive) return;
        if (err instanceof ApiError && err.status === 401) {
          dropSession(SESSION_EXPIRED_MESSAGE);
        } else if (saved && isUnreachable(err)) {
          useSaved();
        } else {
          setAuthError(err instanceof ApiError ? err.message : "無法取得登入資訊，請稍後再試。");
          setAuthChecked(true);
        }
      })
      .finally(() => window.clearTimeout(slow));
    return () => {
      alive = false;
      window.clearTimeout(slow);
    };
  }, [token, teacher, authAttempt, dropSession]);

  // Running on the device's copy: ask the server again until it answers. A 401 signs out.
  useEffect(() => {
    if (!teacherFromDevice) return;
    let alive = true;
    const confirm = () => {
      api
        .me()
        .then((t) => {
          if (!alive) return;
          saveTeacher(t);
          setTeacher(t);
          setTeacherFromDevice(false);
          setReconnects((n) => n + 1);
        })
        .catch(() => undefined);
    };
    confirm();
    window.addEventListener("online", confirm);
    const timer = window.setInterval(confirm, offlineConfig.retryMs);
    return () => {
      alive = false;
      window.removeEventListener("online", confirm);
      window.clearInterval(timer);
    };
  }, [teacherFromDevice]);

  // Load the latest preferences once per signed-in teacher.
  const teacherId = teacher?.id ?? null;
  useEffect(() => {
    if (teacherId === null) return;
    let alive = true;
    api
      .myPreferences()
      .then((p) => {
        if (!alive) return;
        setPreferencesState(p ?? null);
        setPrefsError(false);
        setPrefsFor(teacherId);
      })
      .catch(() => {
        if (!alive) return;
        // Not blocking: the app works with default (no) preferences.
        setPreferencesState(null);
        setPrefsError(true);
        setPrefsFor(teacherId);
      });
    return () => {
      alive = false;
    };
  }, [teacherId, reconnects]);

  const setPreferences = useCallback(
    (prefs: Preferences) => {
      setPreferencesState(prefs);
      setPrefsError(false);
      if (teacherId !== null) setPrefsFor(teacherId);
    },
    [teacherId],
  );

  const patchConfig = useCallback((change: Partial<AppConfig>) => {
    setConfig((prev) => (prev ? { ...prev, ...change } : prev));
  }, []);

  let preferencesStatus: AppContextValue["preferencesStatus"] = "idle";
  if (teacherId !== null) {
    if (prefsFor !== teacherId) preferencesStatus = "loading";
    else preferencesStatus = prefsError ? "error" : "loaded";
  }
  const currentPreferences = teacherId !== null && prefsFor === teacherId ? preferences : null;

  const signIn = useCallback((res: LoginResponse) => {
    saveToken(res.token);
    saveTeacher(res.teacher);
    setTeacherFromDevice(false);
    setSessionNotice(null);
    setAuthError(null);
    setTeacher(res.teacher);
    setToken(res.token);
    setAuthChecked(true);
  }, []);

  const setDisplayName = useCallback(async (name: string | null) => {
    const saved = await api.setDisplayName(name);
    setTeacher((current) => {
      if (!current) return current;
      const next = { ...current, display_name: saved.display_name };
      saveTeacher(next);
      return next;
    });
  }, []);

  const setPublicName = useCallback(async (publicName: string | null) => {
    const saved = await api.setPublicName(publicName);
    setTeacher((current) => {
      if (!current) return current;
      const next = { ...current, public_name: saved.public_name };
      saveTeacher(next);
      return next;
    });
    return saved.public_name;
  }, []);

  const refreshMe = useCallback(async () => {
    const me = await api.me();
    setTeacher((current) => {
      if (!current) return current;
      const next = { ...current, ...me };
      saveTeacher(next);
      return next;
    });
  }, []);

  const logout = useCallback(async () => {
    try {
      await api.logout();
    } catch {
      // logging out locally is enough
    }
    dropSession(null);
  }, [dropSession]);

  const retryAuth = useCallback(() => {
    setAuthError(null);
    setAuthChecked(false);
    setAuthAttempt((n) => n + 1);
  }, []);

  const value = useMemo<AppContextValue>(
    () => ({
      config,
      aiEnabled: config ? config.ai_enabled : true,
      token,
      teacher,
      teacherFromDevice,
      authChecked,
      authError,
      sessionNotice,
      routeChoiceEnabled: config?.route_choice_enabled === true,
      communityEnabled: config?.community_enabled === true,
      communityResourcesEnabled: config?.community_enabled === true && config.community_resources_enabled === true,
      preferences: currentPreferences,
      preferencesStatus,
      setPreferences,
      currentClassId,
      setCurrentClassId,
      patchConfig,
      setDisplayName,
      setPublicName,
      refreshMe,
      signIn,
      logout,
      retryAuth,
    }),
    [
      config,
      token,
      teacher,
      teacherFromDevice,
      authChecked,
      authError,
      sessionNotice,
      currentPreferences,
      preferencesStatus,
      setPreferences,
      currentClassId,
      setCurrentClassId,
      patchConfig,
      setDisplayName,
      setPublicName,
      refreshMe,
      signIn,
      logout,
      retryAuth,
    ],
  );

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const ctx = useContext(AppContext);
  if (!ctx) throw new Error("useApp must be used inside <AppProvider>");
  return ctx;
}

/**
 * The signed-in account when there is an app around, or null: for components that also render
 * on their own (the material viewer in a test, a preview) and only adjust what they offer.
 */
export function useSignedInTeacher(): Teacher | null {
  return useContext(AppContext)?.teacher ?? null;
}


/** A standalone worksheet preview has no AI actions. */
export function useAiEnabled(): boolean {
  return useContext(AppContext)?.aiEnabled ?? false;
}

/** Whether 搭配資源 is offered; false for a pane rendered on its own. */
export function useCommunityResourcesEnabled(): boolean {
  return useContext(AppContext)?.communityResourcesEnabled ?? false;
}
