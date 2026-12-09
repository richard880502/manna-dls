import { expect, it } from "vitest";
import { sheetScaleFor } from "../components/prep/useSheetScale";

it.each([
  [0, 1],
  [40, 1],
  [50.5, 1],
  [56.5, 1.125],
  [62.4, 1.25],
  [68.5, 1.375],
  [74.25, 1.5],
  [120, 1.5],
  [Number.NaN, 1],
])("a pane %s rem wide draws the paper at scale %s", (paneRem, scale) => {
  expect(sheetScaleFor(paneRem)).toBe(scale);
});
