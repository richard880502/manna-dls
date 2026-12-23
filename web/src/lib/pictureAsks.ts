// 需要配圖 (#655): the words and small rules shared by the home chat's last card and the worksheet's
// settings page. A teacher says which part of the sheet needs a picture, and optionally what of.
import type { WsOutput, WsPictureAsk, WsPicturePlace } from "../api/types";

/** The server's limit for 「要畫什麼」. */
export const PICTURE_WHAT_MAX = 120;

/** The order the asks are kept in. */
const PLACES: readonly WsPicturePlace[] = ["warmup", "tasks", "exit_ticket"];

export const MANNA_DECIDES = "Manna 決定";
export const MANNA_DECIDES_HINT = "Manna 覺得有需要才配圖，也可能一張都沒有";

export const PICTURE_PLACEHOLDER: Record<WsPicturePlace, string> = {
  warmup: "例如：學生在餐廳回收餐盤，用來問學生的經驗",
  tasks: "例如：課文提到的地點，讓學生看圖找細節",
  exit_ticket: "例如：一個情境，讓學生用今天學的句子描述",
};

/** The places an output has. 差異化學習單 is not asked about. */
export function asksFor(output: WsOutput): readonly WsPicturePlace[] {
  if (output === "worksheet") return PLACES;
  return output === "comprehension" ? ["tasks"] : [];
}

export function placeLabel(place: WsPicturePlace, output: WsOutput): string {
  if (place === "warmup") return "暖身活動";
  if (place === "exit_ticket") return "Exit ticket";
  return output === "comprehension" ? "題目" : "閱讀任務";
}

/** What is sent: only this output's places, one each, in order, the words trimmed. */
export function cleanAsks(asks: readonly WsPictureAsk[], output: WsOutput): WsPictureAsk[] {
  return asksFor(output).flatMap((place) => {
    const ask = asks.find((a) => a.place === place);
    return ask ? [{ place, what: ask.what.trim().slice(0, PICTURE_WHAT_MAX) }] : [];
  });
}

/** The value of the 「需要配圖」 row: 「Manna 決定」, or the places asked for. */
export function asksValue(asks: readonly WsPictureAsk[], output: WsOutput): string {
  const named = cleanAsks(asks, output).map((a) => placeLabel(a.place, output));
  return named.length > 0 ? named.join("、") : MANNA_DECIDES;
}

/** A stored value (an old draft, a session's options): anything that is not an ask is left out. */
export function readAsks(value: unknown): WsPictureAsk[] {
  if (!Array.isArray(value)) return [];
  return PLACES.flatMap((place) => {
    const found = value.find(
      (a): a is WsPictureAsk => !!a && typeof a === "object" && a.place === place && typeof a.what === "string",
    );
    return found ? [{ place, what: found.what }] : [];
  });
}

/** Under the settings page's chips. */
export const picturesHint = (drawEnabled: boolean): string =>
  drawEnabled
    ? "不選：Manna 覺得有需要才配圖。有選：那一區一定會有圖片的位置。"
    : "這個環境沒有開啟 AI 產圖，會留下位置讓你上傳自己的圖。";
