import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { BlindTestSettings } from "../components/admin/BlindTestSettings";
import { mockApi } from "../test/mockApi";
import type { AiModelSettings as Settings, AiModelValue, BlindRound, BlindTestStatus } from "../api/types";

const envValue: AiModelValue = {
  provider: "openai_compatible",
  model: "gemma-4-31B-it",
  effort: "default",
  timeout_secs: 120,
  thinking: false,
};

const base: Settings = {
  active: envValue,
  source: "env",
  changed_by: null,
  changed_at: null,
  env_default: envValue,
  providers: [
    {
      id: "openai",
      label: "OpenAI（海外）",
      available: true,
      models: ["gpt-6.2-sol", "gpt-6.3-astra"],
      uses_effort: true,
      efforts: ["low", "medium", "high", "xhigh", "max"],
      uses_thinking: false,
      thinking_models: [],
    },
    {
      id: "openai_compatible",
      label: "國網中心（NCHC）",
      available: true,
      models: ["gemma-4-31B-it", "Kimi-K3"],
      uses_effort: true,
      efforts: ["default", "low", "medium", "high"],
      uses_thinking: true,
      thinking_models: ["Kimi-K3"],
    },
  ],
  efforts: ["low", "medium", "high", "xhigh", "max"],
  timeout_range: { min: 30, max: 900 },
};

const suggested = [
  { provider: "openai", model: "gpt-6.2-sol", effort: "medium", thinking: false },
  { provider: "openai", model: "gpt-6.3-astra", effort: "medium", thinking: false },
  { provider: "openai_compatible", model: "gemma-4-31B-it", effort: "default", thinking: false },
  { provider: "openai_compatible", model: "gemma-4-26B-A4B-it", effort: "default", thinking: false },
  { provider: "openai_compatible", model: "Muse-Spark-Open-816B-A42B", effort: "default", thinking: false },
  { provider: "openai_compatible", model: "Mistral-Large-3-675B-Instruct-2512", effort: "default", thinking: false },
  { provider: "openai_compatible", model: "Inkling-2-Small", effort: "default", thinking: false },
  { provider: "openai_compatible", model: "Kimi-K3", effort: "default", thinking: true },
];

const empty: BlindTestStatus = {
  round: null,
  suggested,
  weight_range: { min: 1, max: 100 },
  models_range: { min: 2, max: 12 },
};

const openRound: BlindRound = {
  id: 7,
  started_at: "2026-11-20T08:30:00Z",
  ended_at: null,
  models: [
    {
      id: 11,
      provider: "openai",
      model: "gpt-6.2-sol",
      settings: { provider: "openai", model: "gpt-6.2-sol", effort: "medium", timeout_secs: 120, thinking: false },
      weight: 1,
      stopped_at: null,
      sessions: 4,
      teachers: 3,
      test_latency_ms: 900,
    },
    {
      id: 12,
      provider: "openai_compatible",
      model: "Kimi-K3",
      settings: { provider: "openai_compatible", model: "Kimi-K3", effort: "medium", timeout_secs: 120, thinking: true },
      weight: 2,
      stopped_at: "2026-11-20T09:10:00Z",
      sessions: 1,
      teachers: 1,
      test_latency_ms: 1200,
    },
  ],
};

const stopped: BlindRound = {
  ...openRound,
  models: openRound.models.map((m) => (m.id === 11 ? { ...m, stopped_at: "2026-11-20T09:20:00Z" } : m)),
};

const ended: BlindRound = { ...stopped, ended_at: "2026-11-20T10:00:00Z" };

const passed = (id: number) => ({ test_id: id, ok: true as const, latency_ms: 900, settings: envValue });

afterEach(() => {
  vi.restoreAllMocks();
});

describe("模型盲測 settings", () => {
  it("fills the suggested list, tests each model and keeps 開始盲測 disabled while one failed", async () => {
    let n = 0;
    const api = mockApi({
      "GET /api/admin/blind-test": empty,
      "GET /api/admin/ai-model": base,
      "POST /api/admin/blind-test/tests": () => {
        n += 1;
        return n === 2
          ? { test_id: 202, ok: false, message: "請檢查模型名稱有沒有打錯。" }
          : passed(100 + n);
      },
    });
    const user = userEvent.setup();
    render(<BlindTestSettings />);
    await screen.findByRole("button", { name: "帶入建議名單" });
    expect(screen.getByRole("button", { name: "開始盲測" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "帶入建議名單" }));
    expect(screen.getAllByLabelText("模型")).toHaveLength(8);
    expect(screen.getByRole("button", { name: "開始盲測" })).toBeDisabled();
    for (const button of screen.getAllByRole("button", { name: "測試" })) {
      await user.click(button);
    }
    await waitFor(() => expect(screen.getAllByText(/通過，0.9 秒/)).toHaveLength(7));
    expect(screen.getByText("沒有通過：請檢查模型名稱有沒有打錯。")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "開始盲測" })).toBeDisabled();
    expect(api.callsTo("POST", "/api/admin/blind-test/tests")).toHaveLength(8);
    expect(api.lastBody("POST", "/api/admin/blind-test/tests")).toEqual({
      provider: "openai_compatible",
      model: "Kimi-K3",
      effort: "default",
      timeout_secs: 120,
      thinking: true,
    });
  });

  it("starts the round with every tested model and its weight", async () => {
    vi.spyOn(window, "confirm").mockReturnValue(true);
    let n = 0;
    const api = mockApi({
      "GET /api/admin/blind-test": empty,
      "GET /api/admin/ai-model": base,
      "POST /api/admin/blind-test/tests": () => {
        n += 1;
        return passed(100 + n);
      },
      "POST /api/admin/blind-test/rounds": { round: openRound },
    });
    const user = userEvent.setup();
    render(<BlindTestSettings />);
    await screen.findByRole("button", { name: "帶入建議名單" });
    await user.click(screen.getByRole("button", { name: "帶入建議名單" }));
    for (const button of screen.getAllByRole("button", { name: "測試" })) {
      await user.click(button);
    }
    await waitFor(() => expect(screen.getByRole("button", { name: "開始盲測" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "開始盲測" }));
    await waitFor(() =>
      expect(api.lastBody("POST", "/api/admin/blind-test/rounds")).toEqual({
        models: [
          { test_id: 101, weight: 1 },
          { test_id: 102, weight: 1 },
          { test_id: 103, weight: 1 },
          { test_id: 104, weight: 1 },
          { test_id: 105, weight: 1 },
          { test_id: 106, weight: 1 },
          { test_id: 107, weight: 1 },
          { test_id: 108, weight: 1 },
        ],
      }),
    );
    expect(await screen.findByText(/盲測進行中，從/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "帶入建議名單" })).not.toBeInTheDocument();
  });

  it("shows an open round, stops one model and ends the round", async () => {
    vi.spyOn(window, "confirm").mockReturnValue(true);
    const api = mockApi({
      "GET /api/admin/blind-test": { ...empty, round: openRound },
      "GET /api/admin/ai-model": base,
      "POST /api/admin/blind-test/rounds/7/models/11/stop": { round: stopped },
      "POST /api/admin/blind-test/rounds/7/end": { round: ended },
    });
    const user = userEvent.setup();
    render(<BlindTestSettings />);
    expect(await screen.findByText(/盲測進行中，從/)).toBeInTheDocument();
    expect(screen.getByText("模型（來源）")).toBeInTheDocument();
    expect(screen.getByText("對話數")).toBeInTheDocument();
    expect(screen.getByText("老師數")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "停用" })).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "停用" }));
    await waitFor(() =>
      expect(api.callsTo("POST", "/api/admin/blind-test/rounds/7/models/11/stop")).toHaveLength(1),
    );
    await waitFor(() => expect(screen.queryByRole("button", { name: "停用" })).not.toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "結束這一輪" }));
    await waitFor(() => expect(api.callsTo("POST", "/api/admin/blind-test/rounds/7/end")).toHaveLength(1));
  });

  it("starts NCHC rows at 模型預設 and sends the thinking level with the test", async () => {
    const api = mockApi({
      "GET /api/admin/blind-test": empty,
      "GET /api/admin/ai-model": base,
      "POST /api/admin/blind-test/tests": passed(100),
    });
    const user = userEvent.setup();
    render(<BlindTestSettings />);
    await screen.findByRole("button", { name: "帶入建議名單" });
    await user.click(screen.getByRole("button", { name: "帶入建議名單" }));
    const levels = screen.getAllByLabelText("思考程度");
    expect(levels[0]).toHaveValue("default");
    await user.click(screen.getAllByRole("button", { name: "測試" })[2]!);
    await waitFor(() =>
      expect(api.lastBody("POST", "/api/admin/blind-test/tests")).toEqual({
        provider: "openai_compatible",
        model: "gemma-4-31B-it",
        effort: "default",
        timeout_secs: 120,
        thinking: false,
      }),
    );
  });
});
