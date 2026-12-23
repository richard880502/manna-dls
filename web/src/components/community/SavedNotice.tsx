import { useEffect } from "react";
import { Outlet } from "react-router";
import { dismissSaved, useSavedNotice } from "../../lib/savedNotice";
import { Icon } from "../Icon";

/** How long 「已收藏」 stays up. */
const SAVED_MS = 3_000;

/** Says a 收藏 went through (#646); the pressed button alone is easy to miss. */
function SavedNotice() {
  const id = useSavedNotice();
  useEffect(() => {
    if (id === null) return undefined;
    const timer = setTimeout(dismissSaved, SAVED_MS);
    return () => clearTimeout(timer);
  }, [id]);
  // Gone with its place, so an old one does not show up again later.
  useEffect(() => dismissSaved, []);
  return (
    // Always there, so a screen reader hears what is added to it.
    <div className="com-saved" role="status">
      {id !== null && (
        // Keyed, so a second save is new content and is read out again.
        <p key={id}>
          <Icon name="check" />
          已收藏
        </p>
      )}
    </div>
  );
}

/**
 * Around the 社群 routes: 收藏 is on two of them, and the notice must not be on any other page,
 * where a second status region would be noise.
 */
export function WithSavedNotice() {
  return (
    <>
      <Outlet />
      <SavedNotice />
    </>
  );
}
