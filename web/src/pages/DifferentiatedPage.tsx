import { Link } from "react-router";
import { TIERED_NAME } from "../lib/create";
import { useDocumentTitle } from "../lib/useDocumentTitle";

/**
 * /create/tiered, once the generator of three versions (#632): 差異化學習單 is now a button on a
 * finished worksheet, so this page says where to find it.
 */
export function DifferentiatedPage() {
  useDocumentTitle(TIERED_NAME);
  return (
    <>
      <div className="create-head">
        <h1>{TIERED_NAME}</h1>
        <p className="lead">先做一份一般版，打開後按「差異化學習單」，Manna 會照它加做基礎版和進階版。</p>
      </div>
      <div className="button-row">
        <Link className="primary-button" to="/start/worksheet">
          先做一份一般版
        </Link>
        <Link className="secondary-button" to="/prep">
          打開做好的學習單
        </Link>
      </div>
    </>
  );
}
