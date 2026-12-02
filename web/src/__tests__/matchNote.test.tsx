import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { MatchNote } from "../components/search/MatchNote";

describe("MatchNote", () => {
  it("labels a passage found by the search words 內文", () => {
    render(<MatchNote match={{ fields: ["text"], snippet: "…bicycle rules…" }} q="bicycle" />);
    expect(screen.getByText("內文：")).toBeInTheDocument();
  });

  it("labels the closest passage of a card that matched by meaning 內容相近", () => {
    render(<MatchNote match={{ fields: ["similar"], snippet: "停放規定說明…" }} q="校園腳踏車" />);
    expect(screen.getByText("內容相近：")).toBeInTheDocument();
    expect(screen.queryByText("內文：")).not.toBeInTheDocument();
  });

  it("shows nothing without a passage", () => {
    const { container } = render(<MatchNote match={{ fields: ["title"], snippet: null }} q="x" />);
    expect(container).toBeEmptyDOMElement();
  });
});
