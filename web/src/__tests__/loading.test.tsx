import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Loading } from "../components/common";

describe("Loading (#576)", () => {
  it("without a label draws the content's shape and keeps the word for screen readers", () => {
    const { container } = render(<Loading />);
    expect(container.querySelector(".loading-skeleton")).not.toBeNull();
    expect(container.querySelectorAll(".skeleton-line")).toHaveLength(3);
    expect(screen.getByText("載入中…")).toHaveClass("sr-only");
  });

  it("with a label stays text", () => {
    const { container } = render(<Loading label="Manna 正在潤飾這個欄位…" />);
    expect(container.querySelector(".loading-skeleton")).toBeNull();
    expect(screen.getByText("Manna 正在潤飾這個欄位…")).toHaveClass("loading-text");
  });
});
