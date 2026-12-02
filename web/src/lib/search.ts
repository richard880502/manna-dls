/**
 * Keyword search rules shared by every search box (docs/SEARCH.md). This mirrors
 * `api/src/search.rs`: the browser and the server must agree on what matched.
 *
 * - The text splits at whitespace (also full-width) and 、，,；; 。 into at most MAX_TERMS distinct
 *   lowercase terms; the raw text is cut at MAX_QUERY_CHARS.
 * - A term of ASCII only with a letter is an English word: it must stand as a whole word, with an
 *   optional plural `s`/`es`. Every other term is a substring.
 * - A row matches when every term occurs in at least one of its texts.
 */

export const MAX_QUERY_CHARS = 200;
export const MAX_TERMS = 8;

export interface Term {
  /** An English whole word (plural suffix allowed) rather than a substring. */
  word: boolean;
  text: string;
}

export interface Range {
  start: number;
  end: number;
}

const SEPARATORS = /[\s　、，,；;。]+/u;

/** Lowercases without changing the string's length, so positions in the result fit the original. */
function lower(text: string): string {
  let out = "";
  for (const ch of text) {
    const l = ch.toLowerCase();
    out += l.length === ch.length ? l : ch;
  }
  return out;
}

export function parseQuery(raw: string): Term[] {
  const cut = Array.from(raw).slice(0, MAX_QUERY_CHARS).join("");
  const terms: Term[] = [];
  for (const part of cut.split(SEPARATORS)) {
    if (part === "" || terms.length === MAX_TERMS) continue;
    const text = part.toLowerCase();
    // eslint-disable-next-line no-control-regex
    const word = /^[\x00-\x7f]*$/.test(text) && /[a-z]/.test(text);
    if (!terms.some((t) => t.text === text)) terms.push({ word, text });
  }
  return terms;
}

const isAlnum = (c: string | undefined) => c !== undefined && /^[a-z0-9]$/i.test(c);

/** Where `word` stands as a whole word (plural suffix included) in the lowercased `hay`, from `from`. */
function wordAt(hay: string, word: string, from: number): Range | null {
  let pos = from;
  while (pos <= hay.length) {
    const start = hay.indexOf(word, pos);
    if (start < 0) return null;
    let end = start + word.length;
    const rest = hay.slice(end);
    if (rest.startsWith("es") && !isAlnum(rest[2])) end += 2;
    else if (rest.startsWith("s") && !isAlnum(rest[1])) end += 1;
    if (!isAlnum(hay[start - 1]) && !isAlnum(hay[end])) return { start, end };
    pos = start + word.length;
  }
  return null;
}

function rangesOf(term: Term, hay: string): Range[] {
  const out: Range[] = [];
  if (term.word) {
    let at = wordAt(hay, term.text, 0);
    while (at) {
      out.push(at);
      at = wordAt(hay, term.text, at.end);
    }
  } else {
    let pos = hay.indexOf(term.text);
    while (pos >= 0) {
      out.push({ start: pos, end: pos + term.text.length });
      pos = hay.indexOf(term.text, pos + term.text.length);
    }
  }
  return out;
}

function occursIn(term: Term, text: string): boolean {
  const hay = lower(text);
  return term.word ? wordAt(hay, term.text, 0) !== null : hay.includes(term.text);
}

/** Whether every term occurs in one of `texts`. An empty query matches everything. */
export function matchesAll(texts: ReadonlyArray<string | null | undefined>, raw: string): boolean {
  const present = texts.filter((t): t is string => typeof t === "string");
  return parseQuery(raw).every((term) => present.some((text) => occursIn(term, text)));
}

/** Every occurrence of every term in `text`, sorted, with touching or overlapping ranges merged. */
export function highlightRanges(text: string, raw: string): Range[] {
  const terms = parseQuery(raw);
  if (terms.length === 0 || text === "") return [];
  const hay = lower(text);
  const all = terms.flatMap((term) => rangesOf(term, hay)).sort((a, b) => a.start - b.start || a.end - b.end);
  const merged: Range[] = [];
  for (const r of all) {
    const last = merged[merged.length - 1];
    if (last && r.start <= last.end) last.end = Math.max(last.end, r.end);
    else merged.push({ ...r });
  }
  return merged;
}
