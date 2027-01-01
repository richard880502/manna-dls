import { ClassMemory } from "../components/ClassMemory";
import { useLoadRetry } from "../lib/useLoad";
import { date, shortDate } from "../lib/time";
import { useEffect, useState } from "react";
import { Link, useLocation, useNavigate, useParams } from "react-router";
import { api, errorMessage } from "../api/client";
import type { ClassDetail, CreateClassRequest, LessonRun, SchoolClass } from "../api/types";
import { ClassForm } from "../components/classes/ClassForm";
import { ClassProfile, useClassProfile } from "../components/classes/ClassProfile";
import { ClassUnits } from "../components/classes/ClassUnits";
import { NextLesson } from "../components/classes/NextLesson";
import { ErrorText, LoadError, Loading, Notice } from "../components/common";
import { LeaveConfirm, useLeaveGuard } from "../components/LeaveGuard";
import { useApp } from "../context/AppContext";
import { classSubtitle, unitLessonTitle } from "../lib/classes";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { MetaList } from "../components/MetaList";

/** What 新增班級 passes along when it opens the new class. */
export interface ClassLocationState {
  createdClass?: string;
}

/**
 * 班級頁 (docs/DESIGN_OVERHAUL.md): the class's next lesson with 「開始上課」, then its units
 * (order, this class's progress and note), its lesson records (write-up and review), and its
 * profile. Opening it makes this class the class in play for the unit and lesson pages.
 */
export function ClassPage() {
  const classId = Number(useParams().classId);
  const navigate = useNavigate();
  const location = useLocation();
  const { setCurrentClassId } = useApp();
  const [detail, setDetail] = useState<ClassDetail | null>(null);
  useDocumentTitle(detail?.name ?? "班級");
  const { loadError, setLoadError, attempt, retryLoad } = useLoadRetry();
  const [runs, setRuns] = useState<LessonRun[]>([]);
  // 新增班級 lands here with the new class's name: said once (a reload or Back does not bring it again).
  const [notice] = useState<string | null>(() => {
    const name = (location.state as ClassLocationState | null)?.createdClass;
    return name ? `已建立班級「${name}」。接下來加入單元，就能開始備課。` : null;
  });
  useEffect(() => {
    if ((location.state as ClassLocationState | null)?.createdClass) {
      navigate(location.pathname, { replace: true, state: null });
    }
  }, [location.state, location.pathname, navigate]);

  const patchClass = (c: SchoolClass) => setDetail((prev) => (prev ? { ...prev, ...c } : prev));
  const profileState = useClassProfile(classId, patchClass);
  const { setProfile, profileDirty, saveProfile } = profileState;

  const [editing, setEditing] = useState(false);
  const [confirmArchive, setConfirmArchive] = useState(false);
  const [settingsError, setSettingsError] = useState<string | null>(null);

  const guard = useLeaveGuard(profileDirty);

  useEffect(() => {
    let alive = true;
    api
      .getClass(classId)
      .then((d) => {
        if (!alive) return;
        setDetail(d);
        setProfile(d.class_profile);
        if (d.archived_at === null) setCurrentClassId(d.id);
      })
      .catch((err: unknown) => alive && setLoadError(errorMessage(err)));
    api
      .listRuns(classId)
      .then((list) => alive && setRuns(list))
      // The records are one section; the rest of the page works without them.
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [classId, setCurrentClassId, setProfile, attempt, setLoadError]);

  async function saveSettings(body: CreateClassRequest): Promise<string | null> {
    try {
      patchClass(await api.updateClass(classId, body));
      setEditing(false);
      return null;
    } catch (err) {
      return errorMessage(err);
    }
  }

  async function setArchived(archived: boolean) {
    setSettingsError(null);
    try {
      const updated = archived ? await api.archiveClass(classId) : await api.unarchiveClass(classId);
      if (archived) {
        setCurrentClassId(null);
        navigate("/classes");
        return;
      }
      patchClass(updated);
      setCurrentClassId(updated.id);
    } catch (err) {
      setSettingsError(errorMessage(err));
    }
  }

  if (loadError) return <LoadError message={loadError} retry={retryLoad} />;
  if (!detail) return <Loading />;

  const archived = detail.archived_at !== null;
  const subtitle = classSubtitle(detail, true);
  const next = detail.next_action;
  const showNext = !archived && next !== null && next.kind !== "add_unit";

  return (
    <>
      <p className="crumbs">
        <Link to="/classes">班級</Link> / {detail.name}
      </p>

      {showNext ? (
        <NextLesson
          classId={detail.id}
          kicker={[detail.name, next.kind === "resume_run" ? "上課中" : next.kind === "plan_unit" ? "下一個單元" : "下一節"]}
          next={next}
          headingId="class-heading"
        />
      ) : (
        <div className="page-head">
          <h1 id="class-heading">{detail.name}</h1>
          <MetaList className="lead" items={subtitle} />
        </div>
      )}

      {notice && (
        <p className="quiet-note" role="status">
          {notice}
        </p>
      )}

      {archived && (
        <Notice tone="warn">
          這個班級已在 {date(detail.archived_at)} 封存：資料與課堂紀錄都還在，但不會出現在班級清單。{" "}
          <button type="button" className="text-link" onClick={() => void setArchived(false)}>
            取消封存
          </button>
        </Notice>
      )}

      {!archived && <ClassMemory key={detail.id} classId={detail.id} />}
      <ClassUnits classId={classId} detail={detail} setDetail={setDetail} archived={archived} />

      {runs.length > 0 && (
        <section className="section" aria-labelledby="class-runs-heading">
          <h2 id="class-runs-heading">課堂紀錄</h2>
          <ul className="rows">
            {runs.map((r) => {
              const open = r.ended_at === null;
              const to = open ? `/runs/${r.id}` : `/runs/${r.id}/review`;
              return (
                <li key={r.id} className="row">
                  <div>
                    <h3>
                      <Link to={to}>
                        {unitLessonTitle(r.unit_title, r.lesson_title)}
                      </Link>
                    </h3>
                    <MetaList
                      className="meta"
                      items={[
                        shortDate(r.started_at),
                        `有好事 ${r.good_count} 次`,
                        `有問題 ${r.stuck_count} 次`,
                        open ? "上課中" : r.review_completed_at ? "已補寫" : "還沒補寫",
                      ]}
                    />
                  </div>
                  <p className="side">
                    <Link
                      className={`text-link${!open && r.review_completed_at ? " is-plain" : ""}`}
                      to={to}
                      aria-label={`${open ? "回到課堂" : r.review_completed_at ? "回顧" : "補寫"}：${r.lesson_title} ${shortDate(r.started_at)}`}
                    >
                      {open ? "回到課堂" : r.review_completed_at ? "回顧" : "補寫"}
                    </Link>
                  </p>
                </li>
              );
            })}
          </ul>
        </section>
      )}

      <ClassProfile detail={detail} state={profileState} />

      <section className="section" aria-labelledby="class-settings-heading">
        <div className="head-row">
          <h2 id="class-settings-heading">班級資料</h2>
          {!editing && (
            <span className="actions">
              {!archived && !confirmArchive && (
                <button type="button" className="text-link is-danger" onClick={() => setConfirmArchive(true)}>
                  封存這個班級
                </button>
              )}
              <button type="button" className="secondary-button small-button" onClick={() => setEditing(true)}>
                修改班級資料
              </button>
            </span>
          )}
        </div>
        {editing ? (
          <ClassForm
            initial={{
              name: detail.name,
              grade: detail.grade,
              school_track: detail.school_track,
              course_label: detail.course_label,
              class_profile: detail.class_profile,
              school_year: detail.school_year,
              term: detail.term,
            }}
            submitLabel="儲存班級資料"
            onSubmit={saveSettings}
            onCancel={() => setEditing(false)}
            hideProfile
          />
        ) : (
          <>
            <MetaList className="lead" items={[detail.name, ...subtitle]} />
            {confirmArchive && (
              <div className="notice notice-warn" role="group" aria-label="封存這個班級">
                <p>
                  封存後，這個班級不會出現在班級清單；單元留在備課庫，這班的課堂紀錄與補寫都保留，之後可以取消封存。
                </p>
                <div className="button-row">
                  <button type="button" className="secondary-button" onClick={() => void setArchived(true)}>
                    確定封存
                  </button>
                  <button type="button" className="text-link is-plain" onClick={() => setConfirmArchive(false)}>
                    取消
                  </button>
                </div>
              </div>
            )}
            <ErrorText message={settingsError} />
          </>
        )}
      </section>

      <LeaveConfirm guard={guard} message="離開這頁，尚未儲存的班級特性就會遺失。" onSave={saveProfile} />
    </>
  );
}
