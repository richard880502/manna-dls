import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { WsSheetSupport } from "../api/types";
import { SupportBox } from "../components/prep/SupportBox";

// The preview only reads kind/heading/content/layout, so fixtures leave out the
// server's scaffold `type` rather than invent a member of WsScaffoldType.
function makeSupport(fixture: Partial<WsSheetSupport>): WsSheetSupport {
  return { kind: "Organizer", content: "", ...fixture } as WsSheetSupport;
}

describe("SupportBox", () => {
  it("renders plain content as text when the server sends no layout", () => {
    render(
      <SupportBox
        support={makeSupport({ heading: "Organizer", content: "Message: Okay." })}
      />,
    );

    expect(screen.getByText("Organizer").tagName).toBe("P");
    expect(screen.getByText("Message: Okay.").className).toBe("prep-pre");
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.queryByRole("list")).toBeNull();
  });

  it("renders a fields layout as a chart with row headers and a blank cell", () => {
    render(
      <SupportBox
        support={makeSupport({
          heading: "Organizer",
          content: "Message: Okay.",
          layout: {
            kind: "fields",
            caption: ["Tell the story of your graphic."],
            rows: [
              { label: "Message", given: "Okay." },
              { label: "Body signal", given: "" },
            ],
          },
        })}
      />,
    );

    expect(screen.getByText("Tell the story of your graphic.").className).toBe("prep-pre");

    const table = screen.getByRole("table", { name: "Organizer chart" });
    expect(within(table).getAllByRole("row")).toHaveLength(2);

    const headers = within(table).getAllByRole("rowheader");
    expect(headers.map((header) => header.textContent)).toEqual(["Message", "Body signal"]);
    expect(headers[0]?.getAttribute("scope")).toBe("row");

    const cells = within(table).getAllByRole("cell");
    expect(cells.map((cell) => cell.textContent)).toEqual(["Okay.", ""]);
    expect(cells[0]?.className).toBe("");
    expect(cells[1]?.className).toBe("is-blank");
  });

  it("renders a checklist with one tick per line", () => {
    render(
      <SupportBox
        support={makeSupport({
          kind: "Report",
          heading: "Report checklist",
          content: "Used a graphic. Cited sources.",
          layout: { kind: "checklist", items: ["Used a graphic.", "Cited sources."] },
        })}
      />,
    );

    const items = within(screen.getByRole("list")).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(items.map((item) => item.textContent)).toEqual([
      "Used a graphic.",
      "Cited sources.",
    ]);
    items.forEach((item) => {
      const tick = item.querySelector("span.ws-tick");
      expect(tick).not.toBeNull();
      expect(tick?.getAttribute("aria-hidden")).toBe("true");
    });
  });
});
