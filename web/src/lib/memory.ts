export const SENT_EVENT = "manna:habit-words-sent";

/**
 * Words the teacher typed were just sent where Manna looks for habits without changing what the
 * page watches (a 「改這一區」 request only adds a proposal): the suggestion lists ask again.
 */
export function habitWordsSent() {
  window.dispatchEvent(new Event(SENT_EVENT));
}
