// How many words, sentences or ideas a question shared aloud asks for, and how many its frame has
// room for (#687). The rules are the server's (`worksheet/sharing.rs`); both are tested against
// api/tests/fixtures/worksheet_rules.json.

const NUMBERS = ["one", "two", "three", "four", "five"];
const ORDINALS = ["first", "second", "third", "fourth", "fifth"];
/** What a question asks for, and what its frame calls it. */
const NOUNS: ReadonlyMap<string, string> = new Map([
  ...["word", "phrase", "sentence", "idea", "reason", "example", "fact", "detail", "answer"].map((n) => [n, n] as const),
  ["thing", "idea"],
]);

const NAMED = [...NOUNS.keys()].join("|");
/** 「My second word」, 「The second is」, 「Second, …」; not 「the second paragraph」. */
const NTH = ORDINALS.map((nth) => new RegExp(String.raw`\b${nth}(?:,|\s+(?:one|is|_{3,}|(?:\w+\s+)?(?:${NAMED}))\b)`, "i"));

const OTHERS = String.raw`(?:(?:your|a)\s+(?:partner|classmates?|class|group|team)|the\s+class)\b`;
const BEGINS = String.raw`(?:^|[.!?,;:\n]\s*|\b(?:then|and|now|next|please)\s+)`;
const SHARE = String.raw`(?:share|talk|discuss)\b`;
const SAY = String.raw`(?:read|say|explain|describe|present|report|introduce|retell)\b`;
const ON = String.raw`[^.!?\n]*\b`;
/** An instruction to say something to others: 「Tell your partner …」, 「Read it to the class」. */
const SPEAK = new RegExp(
  String.raw`${BEGINS}(?:(?:tell|turn\s+to)\s+${OTHERS}|${SHARE}${ON}(?:(?:to|with)\s+${OTHERS}|in\s+(?:pairs|groups)\b)|${SAY}${ON}to\s+${OTHERS}|in\s+(?:pairs|groups)\b${ON}${SHARE})`,
  "i",
);
/** A number after one of these is not how many are shared. */
const NOT_SHARED = ["in", "use", "using", "with", "or"];

const words = (text: string) => text.toLowerCase().match(/[a-z0-9]+/g) ?? [];

function numberOf(word: string): number | null {
  const named = NUMBERS.indexOf(word) + 1;
  if (named > 0) return named;
  return /^[1-5]$/.test(word) ? Number(word) : null;
}

/** The first 「two words」, 「a new idea」 or 「one of your sentences」, not 「in two sentences」 or 「two or three ideas」. */
function asked(prompt: string): { count: number; noun: string } | null {
  for (const sentence of prompt.split(/[.!?;:\n]/)) {
    const said = words(sentence);
    for (const [i, word] of said.entries()) {
      const article = word === "a" || word === "an";
      const count = article ? 1 : numberOf(word);
      if (count === null || NOT_SHARED.includes(said[i - 1] ?? "")) continue;
      for (const next of said.slice(i + 1, i + (article ? 3 : 5))) {
        if (numberOf(next) !== null) break;
        const one = count === 1 ? NOUNS.get(next) : undefined;
        const many = !article && next.endsWith("s") ? NOUNS.get(next.slice(0, -1)) : undefined;
        const noun = one ?? many;
        if (noun) return { count, noun };
      }
    }
  }
  return null;
}

function room(frame: string, count: number, noun: string): number {
  const own = frame.split("\n").filter((l) => !l.startsWith("Partner:")).join("\n");
  const said = words(own);
  const highest = Math.max(...NTH.map((nth, i) => (nth.test(own) ? i + 1 : 0)));
  const named = said.filter((w, i) => NOUNS.get(w) === noun && said[i + 1] === "is").length;
  const rows = count > 1 ? (own.match(/_{3,}(?:,?\s*\b(?:and|or)\s+_{3,}|,\s*_{3,})+/g) ?? []) : [];
  return Math.max(1, highest, named, ...rows.map((r) => r.match(/_{3,}/g)?.length ?? 0));
}

/** Null when the question is not shared aloud or does not say how many. */
export function shareCounts(prompt: string, frame: string): { asked: number; room: number } | null {
  const task = SPEAK.test(prompt) ? asked(prompt) : null;
  return task && { asked: task.count, room: room(frame, task.count, task.noun) };
}

/** What the teacher reads under a frame that has room for another number than the question asks. */
export function shareCountNote(prompt: string, frame: string): string | null {
  const counts = frame.trim() === "" ? null : shareCounts(prompt, frame);
  if (!counts || counts.asked === counts.room) return null;
  const only = counts.room < counts.asked ? "只有" : "有";
  return `題目要分享 ${counts.asked} 個，句型${only} ${counts.room} 個，請檢查。`;
}
