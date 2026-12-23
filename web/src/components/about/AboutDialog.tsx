import { useCallback, useId } from "react";
import { saveAboutSeen } from "../../lib/storage";
import { Dialog } from "../Dialog";
import { Lupine } from "../shell/Lupine";
import { AboutText } from "./AboutText";

/** 「關於蔓娜」 as a pop-up (#631). Closing it in any way marks it as seen on this browser. */
export function AboutDialog({ onClose, returnFocus }: { onClose: () => void; returnFocus?: () => HTMLElement | null }) {
  const greetingId = useId();
  const close = useCallback(() => {
    saveAboutSeen();
    onClose();
  }, [onClose]);

  return (
    <Dialog
      title="關於蔓娜"
      className="about-dialog"
      describedBy={greetingId}
      initialFocus=".about-greeting"
      returnFocus={returnFocus}
      onClose={close}
    >
      <AboutText greetingId={greetingId} mark={<Lupine className="side-lupine about-dialog-mark" />} />
      <button type="button" className="primary-button about-dialog-done" onClick={close}>
        知道了
      </button>
    </Dialog>
  );
}
