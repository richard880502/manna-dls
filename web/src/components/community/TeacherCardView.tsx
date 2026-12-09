import { Fragment, type ReactNode } from "react";
import type { Avatar as AvatarData, TeacherCardProfile } from "../../api/types";
import { Avatar, type AvatarSource } from "../avatar/Avatar";
import { Icon } from "../Icon";

/** The first character of a card name, drawn as the round icon (there are no photos). */
export function cardInitial(name: string): string {
  // Array.from, not name[0]: a name may start with a character outside the basic plane, and
  // name[0] would cut such a character in half.
  const [first] = Array.from(name.trim());
  return first ?? "";
}

/**
 * 個人設定's camera on the 大頭貼 (#341): the whole picture is one button, named 換大頭貼, that
 * opens `picker` under it.
 */
export type ChangeAvatar = { open: boolean; controls: string; onToggle: () => void; picker: ReactNode };

/**
 * The top of a card page and of 個人設定 (#313, #341), laid out like a profile: a band of colour
 * across the top, the 大頭貼 sitting on its lower edge, and under it her 公開名稱, one line of
 * 學段 · 科目 · 年資, the intro and the keywords she turned on. The same component is used in both
 * places so the preview in 個人設定 cannot drift from what other teachers see; only 個人設定 passes
 * the badge, the action, the camera and what goes under the keywords.
 */
export function TeacherCardHeader({
  name,
  placeholder = false,
  avatarName,
  avatar = null,
  avatarSource = null,
  profile,
  isMine = false,
  level = 1,
  badge = null,
  action = null,
  changeAvatar = null,
  children = null,
}: {
  name: string;
  /** `name` stands in for a 公開名稱 she has not chosen yet (「還沒有公開名稱」), so it is drawn quiet. */
  placeholder?: boolean;
  /** Whose 大頭貼 it is, for its letter and its label; `name` unless that is a placeholder. */
  avatarName?: string;
  avatar?: AvatarData | null;
  /** Where an uploaded picture is read from: the card's key, or her own. */
  avatarSource?: AvatarSource | null;
  profile: TeacherCardProfile | null;
  isMine?: boolean;
  /** The name's heading level: 1 on the card page, 2 at the top of 個人設定. */
  level?: 1 | 2;
  /** On the band, top right (個人設定's 「其他老師看到的你」). */
  badge?: ReactNode;
  /** Right of the 大頭貼, under the band (個人設定's 看看我的名片). */
  action?: ReactNode;
  changeAvatar?: ChangeAvatar | null;
  /** Under the keywords (個人設定's counts and next steps). */
  children?: ReactNode;
}) {
  const Heading = level === 1 ? "h1" : "h2";
  const face = (
    <Avatar name={avatarName ?? name} avatar={avatar} source={avatarSource} size="xl" className="tcard-avatar" />
  );
  // Only the rows she turned on, run together on one line. 年資 is a band like 「4–7 年」, never the year.
  const facts: [string, string][] = [];
  if (profile !== null) {
    if (profile.stage !== null) facts.push(["stage", profile.stage]);
    if (profile.subject !== null) facts.push(["subject", profile.subject]);
    if (profile.years !== null) facts.push(["years", `年資 ${profile.years}`]);
  }

  return (
    <header className="tcard-head">
      <div className="tcard-cover">{badge}</div>
      <div className="tcard-face">
        {changeAvatar === null ? (
          face
        ) : (
          <button
            type="button"
            className="tcard-avatar-button"
            aria-label="換大頭貼"
            aria-expanded={changeAvatar.open}
            aria-controls={changeAvatar.controls}
            onClick={changeAvatar.onToggle}
          >
            {face}
            {/* Always there, not only on hover: a finger cannot hover. */}
            <span className="tcard-camera">
              <Icon name="camera" />
            </span>
          </button>
        )}
      </div>
      {action !== null && <div className="tcard-action">{action}</div>}
      {changeAvatar?.open && (
        <div className="tcard-picker" id={changeAvatar.controls}>
          {changeAvatar.picker}
        </div>
      )}
      <Heading className={placeholder ? "tcard-name is-placeholder" : "tcard-name"}>
        {name}
        {isMine && !placeholder && <span className="soft-tag">你</span>}
      </Heading>
      {facts.length > 0 && (
        <p className="tcard-facts">
          {facts.map(([kind, text], index) => (
            <Fragment key={kind}>
              {index > 0 && <span aria-hidden="true"> · </span>}
              <span>{text}</span>
            </Fragment>
          ))}
        </p>
      )}
      {profile !== null && profile.intro !== null && <p className="tcard-intro">{profile.intro}</p>}
      {profile !== null && profile.tags.length > 0 && (
        <ul className="tcard-tags">
          {profile.tags.map((tag) => (
            <li key={tag}>
              <span className="soft-tag">{tag}</span>
            </li>
          ))}
        </ul>
      )}
      {children}
    </header>
  );
}
