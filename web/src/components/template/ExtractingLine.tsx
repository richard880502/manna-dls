import { MannaWorking } from "../common";
import { EXTRACTING_LINE } from "../../lib/templates";

/** The line shown while Manna reads a worksheet's design. */
export function ExtractingLine() {
  return (
    <MannaWorking className="manna-label template-extracting">
      {EXTRACTING_LINE}
    </MannaWorking>
  );
}
