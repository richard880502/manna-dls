import { useState } from "react";
import { useLocation } from "react-router";
import { AboutDialog } from "../components/about/AboutDialog";
import { useAboutDialog } from "../components/about/useAboutDialog";
import { HomeAnnouncements } from "../components/announcements/HomeAnnouncements";
import { ResearchConsentDialog } from "../components/consent/ResearchConsentDialog";
import { useResearchPrompt } from "../components/consent/useResearchPrompt";
import { useApp } from "../context/AppContext";
import { ActivityStrip } from "../components/home/ActivityStrip";
import { GrowthCard } from "../components/home/GrowthCard";
import { MyShares } from "../components/home/MyShares";
import { HomeChat } from "../components/start/HomeChat";
import { RecentPreps } from "../components/home/RecentPreps";
import { SetupChecklist } from "../components/home/SetupChecklist";
import { Trending } from "../components/home/Trending";
import { OncePerPage } from "../components/OncePerPage";
import { Greeting } from "../components/shell/Greeting";
import { useShellHome } from "../components/shell/useShellHome";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useMediaQuery, WIDE_QUERY } from "../lib/useMediaQuery";

/**
 * 首頁: 「完成設定」 while something is left to set up (#313 B), what happened lately (a strip), her
 * three latest preps and what she added to her unit ideas, and the conversation window that asks
 * the questions (#321) closing the column, its composer at the bottom like a chat. With 社群 on, a
 * right column shows 社群動態 and 我的分享; with it off the main column takes the width.
 */
export function PrepHomePage() {
  useDocumentTitle("首頁");
  const { communityEnabled } = useApp();
  const location = useLocation();
  const wide = useMediaQuery(WIDE_QUERY);
  const shell = useShellHome();
  const home = shell?.data ?? null;
  const about = useAboutDialog();
  // Pressing an announcement in the bell shows that announcement, nothing else first.
  const [askConsent] = useState(!new URLSearchParams(location.search).has("announcement"));
  const research = useResearchPrompt(askConsent);
  return (
    <OncePerPage>
      <h1 className="sr-only">首頁</h1>
      {!wide && <Greeting className="home-greeting" />}
      <SetupChecklist />
      <div className={`home-grid${communityEnabled ? " has-side" : ""}`}>
        <ActivityStrip lookback={home?.lookback ?? null} />
        <div className="home-main">
          <RecentPreps />
          <GrowthCard growth={home?.growth ?? null} />
          <HomeChat key={location.key} />
        </div>
        {communityEnabled && (
          <aside className="home-side" aria-label="社群動態">
            <Trending />
            <MyShares />
          </aside>
        )}
      </div>
      {about.open && <AboutDialog onClose={about.close} />}
      {/* Never two windows: the introduction, then the research question, then announcements. */}
      {!about.open && research.statement && (
        <ResearchConsentDialog statement={research.statement} onClose={research.close} />
      )}
      <HomeAnnouncements held={about.open || research.waiting || research.statement !== null} />
    </OncePerPage>
  );
}
