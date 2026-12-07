import { Navigate } from "react-router";
import { Loading } from "../components/common";
import { MyCardEditor } from "../components/community/MyCardEditor";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";

export { INTRO_MAX, STAGE_MAX, SUBJECT_MAX, previewProfile } from "../components/community/MyCardEditor";

/**
 * 「我的名片」 (/community/my-card, issue #313): the teacher decides what her 「王老師」 card shows.
 * Every item is off by default, and the preview beside the form is what the other teachers see.
 */
export function MyCardPage() {
  const { config, communityEnabled } = useApp();
  useDocumentTitle("我的名片");
  if (config === null) return <Loading />;
  if (!communityEnabled) return <Navigate to="/" replace />;
  return (
    <section className="mycard-page">
      <h1>我的名片</h1>
      <p>
        其他老師在社群點你的名字，會看到你用同一個名字分享的作品。用「王老師」分享時，名片上還可以放下面這些資訊；每一項都要你勾選「放上名片」才會顯示，預設都不公開。
      </p>
      <MyCardEditor />
    </section>
  );
}
