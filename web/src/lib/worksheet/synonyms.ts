// Drafted with meta-models/Muse-Glimmer-1.5-30B (#687).
import type { WsBlock, WsLevel, WsItem, WsScaffold } from "../../api/types";
import { letter } from "./print";
import { editedOrigin, newId, newItem } from "./items";

export type Picks = Array<{ word: string; similar: string; opposite: string }>;

interface RelationEntry {
  word: string;
  answer: string;
}

interface Relation {
  baseHeading: string;
  column: string;
  adjective: string;
  article: string;
  entries: RelationEntry[];
}

function chunk<T>(values: readonly T[], size: number): T[][] {
  const chunks: T[][] = [];
  for (let start = 0; start < values.length; start += size) {
    chunks.push(values.slice(start, start + size));
  }
  return chunks;
}

function shuffled(values: readonly string[]): string[] {
  const copy = [...values];
  for (let i = copy.length - 1; i > 0; i -= 1) {
    const j = Math.floor(Math.random() * (i + 1));
    const current = copy[i] as string;
    const swapped = copy[j] as string;
    copy[i] = swapped;
    copy[j] = current;
  }
  if (copy.length > 1 && copy.every((value, index) => value === values[index])) {
    const first = copy[0];
    if (first !== undefined) {
      copy.push(first);
      copy.shift();
    }
  }
  return copy;
}

export function applySynonyms(block: WsBlock, levels: WsLevel[], picks: Picks): WsBlock {
  const similarEntries: RelationEntry[] = [];
  const oppositeEntries: RelationEntry[] = [];

  for (const pick of picks) {
    const word = pick.word.trim();
    if (!word) {
      continue;
    }
    const similar = pick.similar.trim();
    if (similar) {
      similarEntries.push({ word, answer: similar });
    }
    const opposite = pick.opposite.trim();
    if (opposite) {
      oppositeEntries.push({ word, answer: opposite });
    }
  }

  if (similarEntries.length === 0 && oppositeEntries.length === 0) {
    return block;
  }

  const base = { ...block };
  delete base.synonym_review;

  const relations: Relation[] = [
    {
      baseHeading: "Similar words",
      column: "Similar word",
      adjective: "similar",
      article: "a",
      entries: similarEntries,
    },
    {
      baseHeading: "Opposite words",
      column: "Opposite word",
      adjective: "opposite",
      article: "an",
      entries: oppositeEntries,
    },
  ];

  const items: WsItem[] = [];
  const scaffolds: WsScaffold[] = [];

  for (const relation of relations) {
    if (relation.entries.length === 0) {
      continue;
    }

    const groups = chunk(relation.entries, 12);
    for (const [groupIndex, group] of groups.entries()) {
      const heading = groups.length === 1 ? relation.baseHeading : `${relation.baseHeading} ${groupIndex + 1}`;

      scaffolds.push({
        id: newId("s"),
        type: "instructional",
        kind: "標示關鍵概念或字彙",
        content: shuffled(group.map((entry) => entry.answer)).join(" / "),
        steps: [],
        levels: [...levels],
        auto: false,
        origin: "teacher",
        heading,
      });

      const item = newItem(levels);
      items.push({
        ...item,
        answer_format: "表格整理",
        prompt: `Write ${relation.article} ${relation.adjective} word from the “${heading}” box for each word.`,
        answer: group.map((entry) => `${entry.word}: ${entry.answer}`).join(" / "),
        levels: [...levels],
        table: {
          columns: [relation.column],
          rows: group.length,
          label_heading: "Word",
          row_labels: group.map((entry) => entry.word),
        },
      });
    }
  }

  return {
    ...base,
    enabled: true,
    origin: editedOrigin(block.origin),
    instructions: "Match the words in each box to the words in the table.",
    items,
    scaffolds,
  };
}

export function resolveReview(blocks: WsBlock[], id: string, next: WsBlock | null): WsBlock[] {
  const replaced = blocks.flatMap((block) => (block.id === id ? (next ? [next] : []) : [block]));
  let index = 0;
  return replaced.map((block) => {
    if (!block.enabled || block.kind === "exit_ticket") return block;
    const title = block.title.replace(/^Part [A-Z]\d* · /, `Part ${letter(index++)} · `);
    return title === block.title ? block : { ...block, title };
  });
}
