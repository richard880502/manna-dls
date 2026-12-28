import type { ProcessItem, ProcessKind } from "../../api/types";

const DESIGN_KINDS: readonly ProcessKind[] = ["core", "chat", "version"];

/** 「教學設計歷程」; everything else is 「課堂與反思紀錄」. */
export const isDesign = (item: Pick<ProcessItem, "kind">) => DESIGN_KINDS.includes(item.kind);

export interface ProcessGroup<T extends ProcessItem> {
  key: string;
  name: string;
  kind: ProcessKind;
  items: T[];
}

/** The items under their group's name, both in the server's order. */
export function groupProcess<T extends ProcessItem>(items: readonly T[]): ProcessGroup<T>[] {
  const groups = new Map<string, ProcessGroup<T>>();
  for (const item of items) {
    const key = `${item.kind}|${item.group}`;
    const group = groups.get(key);
    if (group) group.items.push(item);
    else groups.set(key, { key, name: item.group, kind: item.kind, items: [item] });
  }
  return [...groups.values()];
}
