import { Link, Navigate, useParams } from "react-router";
import { api } from "../api/client";
import { GuidedStart } from "../components/start/GuidedStart";
import { OncePerPage } from "../components/OncePerPage";
import { HOME_NAME, isTool, type HomeTool } from "../lib/create";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { START_BACK, isHomeTool } from "../lib/start";
import { useLoad } from "../lib/useLoad";

/**
 * The guided start (/start/:tool): the home tiles' questions, one at a time. A tool that is not a
 * home tile still has its own page (/create/:tool), so it goes there instead.
 */
export function StartPage() {
  const { tool } = useParams();
  if (!isHomeTool(tool)) {
    return isTool(tool) ? <Navigate to={`/create/${tool}`} replace /> : <Navigate to="/" replace />;
  }
  return <StartPageBody tool={tool} />;
}

function StartPageBody({ tool }: { tool: HomeTool }) {
  useDocumentTitle(HOME_NAME[tool]);
  const units = useLoad(api.listUnits);
  return (
    <OncePerPage>
      <div className="start-page">
        <header className="start-head">
          <Link className="text-link is-plain" to="/">
            {START_BACK}
          </Link>
          <h1>{HOME_NAME[tool]}</h1>
        </header>
        <GuidedStart key={tool} tool={tool} units={units.data} />
      </div>
    </OncePerPage>
  );
}
