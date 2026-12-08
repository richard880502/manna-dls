import type { Avatar as AvatarData, TeacherCardProfile } from "../../api/types";
import { Avatar, type AvatarSource } from "../avatar/Avatar";

/** The first character of a card name, drawn as the round icon (there are no photos). */
export function cardInitial(name: string): string {
  // Array.from, not name[0]: a name may start with a character outside the basic plane, and
  // name[0] would cut such a character in half.
  const [first] = Array.from(name.trim());
  return first ?? "";
}

/**
 * The top of a card page and of the previews of it (個人設定, the account menu): the 大頭貼, her
 * 公開名稱 and the public profile she turned on. The same component is used everywhere so a preview
 * cannot drift from what other teachers see.
 */
export function TeacherCardHeader({
  name,
  avatar = null,
  avatarSource = null,
  profile,
  isMine = false,
  level = 1,
}: {
  name: string;
  avatar?: AvatarData | null;
  /** Where an uploaded picture is read from: the card's key, or her own. */
  avatarSource?: AvatarSource | null;
  profile: TeacherCardProfile | null;
  isMine?: boolean;
  /** The name's heading level: 1 on the card page, lower inside 我的名片's preview. */
  level?: 1 | 3;
}) {
  const Heading = level === 1 ? "h1" : "h3";
  const rows = profile === null ? false : profile.stage !== null || profile.subject !== null || profile.years !== null;
  return (
    <header className="tcard-head">
      <Avatar name={name} avatar={avatar} source={avatarSource} size="lg" className="tcard-avatar" />
      <Heading className="tcard-name">
        {name}
        {isMine && <span className="soft-tag">你</span>}
      </Heading>
      {profile !== null && (
        <>
          {profile.intro !== null && <p className="tcard-intro">{profile.intro}</p>}
          {/* Only the rows she turned on. 年資 is a band like 「4–7 年」, never the year itself. */}
          {rows && (
          <dl className="tcard-profile">
            {profile.stage !== null && (
              <>
                <dt>任教學段</dt>
                <dd>{profile.stage}</dd>
              </>
            )}
            {profile.subject !== null && (
              <>
                <dt>科目</dt>
                <dd>{profile.subject}</dd>
              </>
            )}
            {profile.years !== null && (
              <>
                <dt>年資</dt>
                <dd>{profile.years}</dd>
              </>
            )}
          </dl>
          )}
          {profile.tags.length > 0 && (
            <ul className="tcard-tags">
              {profile.tags.map((tag) => (
                <li key={tag}>
                  <span className="soft-tag">{tag}</span>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </header>
  );
}
