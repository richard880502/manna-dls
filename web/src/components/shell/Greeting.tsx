import { useApp } from "../../context/AppContext";

/** 早安 before noon, 午安 until evening, 晚安 after. */
export function hello(hour: number): string {
  if (hour >= 5 && hour < 12) return "早安";
  if (hour >= 12 && hour < 18) return "午安";
  return "晚安";
}

/** 「早安，{稱呼}」; without a 稱呼 she is 「老師」. */
export function greetingText(displayName: string | null | undefined, now: Date = new Date()): string {
  return `${hello(now.getHours())}，${displayName?.trim() || "老師"}`;
}

/** The home page's greeting: in the top bar on a wide screen, at the top of the page on a narrow one. */
export function Greeting({ className }: { className: string }) {
  const { teacher } = useApp();
  return <p className={className}>{greetingText(teacher?.display_name)}</p>;
}
