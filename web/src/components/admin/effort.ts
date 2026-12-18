import type { AiModelProvider } from "../../api/types";

/** 國網中心叫「思考程度」，OpenAI 叫「推理強度」（#626）。 */
export function effortName(provider: AiModelProvider | undefined): string {
  return provider?.id === "openai_compatible" ? "思考程度" : "推理強度";
}

/** 選單上的文字：default 是「模型預設（不送出）」，其他照原值。 */
export function effortLabel(effort: string): string {
  return effort === "default" ? "模型預設（不送出）" : effort;
}

/** 摘要裡的短文字。 */
export function effortShort(effort: string): string {
  return effort === "default" ? "模型預設" : effort;
}

/** 換到這個來源時的預設：有 default 就用 default，否則 medium。 */
export function defaultEffort(provider: AiModelProvider | undefined): string {
  return provider?.efforts.includes("default") ? "default" : "medium";
}

/** 目前的值在這個來源可用就留著，否則換成這個來源的預設。 */
export function effortFor(provider: AiModelProvider | undefined, effort: string): string {
  return provider?.efforts.includes(effort) ? effort : defaultEffort(provider);
}
