type DateValue = string | Date | null | undefined;

function parseDate(value: DateValue): Date | null {
  if (!value) return null;
  const parsed = typeof value === "string" ? new Date(value) : value;
  return Number.isNaN(parsed.getTime()) ? null : parsed;
}

const pad = (value: number) => String(value).padStart(2, "0");
const hoursMinutes = (value: Date) => `${pad(value.getHours())}:${pad(value.getMinutes())}`;
const fullDate = (value: Date) => `${value.getFullYear()}/${pad(value.getMonth() + 1)}/${pad(value.getDate())}`;
const monthDay = (value: Date) => `${value.getMonth() + 1}/${value.getDate()}`;

/** Dates and clocks are local. A missing or invalid date displays as an empty string. */
export function clock(value: DateValue): string {
  const parsed = parseDate(value);
  return parsed ? hoursMinutes(parsed) : "";
}

export function clockWithSeconds(value: DateValue): string {
  const parsed = parseDate(value);
  return parsed ? `${hoursMinutes(parsed)}:${pad(parsed.getSeconds())}` : "";
}

export function dateTime(value: DateValue): string {
  const parsed = parseDate(value);
  return parsed ? `${fullDate(parsed)} ${hoursMinutes(parsed)}` : "";
}

export function shortDateTime(value: DateValue): string {
  const parsed = parseDate(value);
  return parsed ? `${monthDay(parsed)} ${hoursMinutes(parsed)}` : "";
}

export function date(value: DateValue): string {
  const parsed = parseDate(value);
  return parsed ? fullDate(parsed) : "";
}

export function shortDate(value: DateValue): string {
  const parsed = parseDate(value);
  return parsed ? monthDay(parsed) : "";
}

/** An ISO time in milliseconds, for sorting; 0 (not NaN) for an invalid date. */
export const millis = (iso: string) => {
  const t = Date.parse(iso);
  return Number.isNaN(t) ? 0 : t;
};

/** Elapsed time as HH:MM:SS. */
export function elapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  return `${pad(Math.floor(total / 3600))}:${pad(Math.floor((total % 3600) / 60))}:${pad(total % 60)}`;
}

/** 「剛剛」「2 小時前」「3 天前」; a week or more ago, the date. */
export function relativeTime(value: DateValue, now: number = Date.now()): string {
  const parsed = parseDate(value);
  if (!parsed) return "";
  const minutes = Math.floor((now - parsed.getTime()) / 60000);
  if (minutes < 1) return "剛剛";
  if (minutes < 60) return `${minutes} 分鐘前`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} 小時前`;
  const days = Math.floor(hours / 24);
  return days < 7 ? `${days} 天前` : shortDate(parsed);
}
