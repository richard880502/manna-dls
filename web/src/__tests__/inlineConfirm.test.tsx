import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";
import { expect, it } from "vitest";
import { InlineConfirm } from "../components/InlineConfirm";

it("returns focus after cancellation and after async deletion of the whole row", async () => {
  let finishDelete!: () => void;
  const deleting = new Promise<void>((resolve) => { finishDelete = resolve; });

  function List() {
    const heading = useRef<HTMLHeadingElement>(null);
    const [visible, setVisible] = useState(true);
    return (
      <>
        <h1 ref={heading} tabIndex={-1}>我的作品</h1>
        {visible && (
          <InlineConfirm
            question="確定刪除？"
            onConfirm={async () => {
              await deleting;
              setVisible(false);
            }}
            focusAfterConfirm={() => heading.current}
          />
        )}
      </>
    );
  }

  const user = userEvent.setup();
  render(<List />);
  await user.click(screen.getByRole("button", { name: "刪除" }));
  const cancel = screen.getByRole("button", { name: "不刪" });
  expect(cancel).toHaveFocus();
  await user.keyboard("{Enter}");
  const trigger = screen.getByRole("button", { name: "刪除" });
  expect(trigger).toHaveFocus();

  await user.keyboard("{Enter}");
  await user.click(screen.getByRole("button", { name: "確定刪除" }));
  finishDelete();
  await waitFor(() => expect(screen.getByRole("heading", { name: "我的作品" })).toHaveFocus());
});
