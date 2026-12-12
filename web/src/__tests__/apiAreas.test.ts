import { expect, it } from "vitest";
import { api } from "../api/client";

const modules = import.meta.glob<Record<string, unknown>>(
  ["../api/*.ts", "!../api/client.ts", "!../api/http.ts"],
  { eager: true },
);

it("exposes every API area key exactly once", () => {
  const owners = new Map<string, string>();
  const duplicates = [];

  for (const [file, exports] of Object.entries(modules)) {
    for (const [name, area] of Object.entries(exports)) {
      if (!name.endsWith("Api") || typeof area !== "object" || area === null) continue;
      for (const key of Object.keys(area)) {
        const previous = owners.get(key);
        if (previous) {
          duplicates.push({ key, areas: [previous, file] });
        } else {
          owners.set(key, file);
        }
      }
    }
  }

  expect(duplicates).toEqual([]);
  expect([...owners.keys()].sort()).toEqual(Object.keys(api).sort());
});
