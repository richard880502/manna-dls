import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createBrowserRouter, RouterProvider } from "react-router";
import "@fontsource-variable/noto-sans-tc";
import "@fontsource-variable/noto-serif-tc";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/components.css";
import "./styles/shell.css";
import "./styles/core.css";
import "./styles/help.css";
import "./styles/prefs.css";
import "./styles/admin.css";
import "./styles/record.css";
import "./styles/views.css";
import "./styles/sop.css";
import "./styles/worksheet.css";
import "./styles/materials.css";
import "./styles/templates.css";
import "./styles/prep.css";
import "./styles/workspace.css";
import "./styles/home.css";
import "./styles/start.css";
import "./styles/library.css";

// Feature styles follow the shared styles they extend.
import "./components/adminLibrary/adminLibrary.css";
import "./styles/community.css";
import "./styles/draftReview.css";
import "./styles/coreRevision.css";
import "./components/shell/searchAboutMe.css";
import "./components/knowledge/knowledge.css";
import "./components/mywork/mywork.css";

import { App } from "./App";
import { watchInstallPrompt } from "./pwa/install";
import { registerServiceWorker } from "./pwa/register";
import { keyFreshEntry } from "./lib/longMaterial";

watchInstallPrompt();
registerServiceWorker();

// Before the router is created: a fresh entry gets a key of its own, so its draft is not another's.
keyFreshEntry();

// A data router (one splat route, the app keeps its own <Routes>) so pages can hold an
// in-app navigation while they have unsaved changes (useBlocker).
const router = createBrowserRouter([{ path: "*", element: <App /> }]);

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <RouterProvider router={router} />
    </StrictMode>,
  );
}
