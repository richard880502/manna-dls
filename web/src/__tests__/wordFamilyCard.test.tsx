import { render, screen, fireEvent } from "@testing-library/react";
import { it, expect, vi } from "vitest";
import { WordFamilyCard } from "../components/worksheet/WordFamilyCard";

const content =
  "Word: devotion\nPrefix: de- (from)\nRoot: vot (vow)\nSuffix: -ion (makes a noun)\nFamily: devote (v.), devotion (n.)\nSource: Wiktionary (CC BY-SA 4.0) / MorphyNet (CC BY-SA 3.0)";

it("renders preview content", () => {
  const { container } = render(<WordFamilyCard content={content} disabled />);
  expect(container.textContent ?? "").toContain("devotion");
  expect(container.textContent ?? "").toContain("de- (from)");
  expect(container.textContent ?? "").toContain("vot (vow)");
  expect(container.textContent ?? "").toContain("-ion (makes a noun)");
  expect(container.textContent ?? "").toContain("Family: devote (v.), devotion (n.)");
  expect(container.textContent ?? "").toContain(
    "Source: Wiktionary (CC BY-SA 4.0) / MorphyNet (CC BY-SA 3.0)",
  );
});

it("calls onChange with updated root and preserves other lines", () => {
  const onChange = vi.fn();
  render(<WordFamilyCard content={content} onChange={onChange} />);
  fireEvent.change(screen.getByDisplayValue("vot (vow)"), { target: { value: "vot (promise)" } });
  expect(onChange).toHaveBeenCalledWith(
    "Word: devotion\nPrefix: de- (from)\nRoot: vot (promise)\nSuffix: -ion (makes a noun)\nFamily: devote (v.), devotion (n.)\nSource: Wiktionary (CC BY-SA 4.0) / MorphyNet (CC BY-SA 3.0)",
  );
});

it("does not show Root for family-only content", () => {
  const { container } = render(
    <WordFamilyCard
      content={"Word: dread\nFamily: dread (v.), dreadful (adj.)\nSource: MorphyNet (CC BY-SA 3.0)"}
      disabled
    />,
  );
  expect(container.textContent ?? "").toContain("dread");
  expect(container.textContent ?? "").toContain("Family: dread (v.), dreadful (adj.)");
  expect(container.textContent ?? "").toContain("Source: MorphyNet (CC BY-SA 3.0)");
  expect(container.textContent ?? "").not.toContain("Root");
});
