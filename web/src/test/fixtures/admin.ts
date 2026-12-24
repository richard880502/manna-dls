import type { AiModelProvider, AiModelSettings, AiModelValue } from "../../api/types";

const FAKE: AiModelValue = { provider: "fake", model: "fake", effort: "low", timeout_secs: 60, thinking: false };

/** The answer of GET /api/admin/ai-model for tests that do not look at it. */
export const aiModelSettings = (overrides: Partial<AiModelSettings> = {}): AiModelSettings => ({
  active: FAKE,
  source: "env",
  changed_by: null,
  changed_at: null,
  env_default: FAKE,
  providers: [],
  efforts: ["low"],
  timeout_range: { min: 30, max: 900 },
  ...overrides,
});

/** The NCHC model a server takes from its environment. */
export const envValue: AiModelValue = {
  provider: "openai_compatible",
  model: "gemma-4-31B-it",
  effort: "default",
  timeout_secs: 120,
  thinking: false,
};

/** OpenAI, with the key and the models the test says, and NCHC. */
export const aiModelProviders = (openai: Pick<AiModelProvider, "available" | "models">): AiModelProvider[] => [
  {
    id: "openai",
    label: "OpenAI（海外）",
    uses_effort: true,
    efforts: ["low", "medium", "high", "xhigh", "max"],
    uses_thinking: false,
    thinking_models: [],
    ...openai,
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
];
