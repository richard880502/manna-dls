import { useId, useState, type ReactElement } from "react";
import { Link } from "react-router";
import { api } from "../../api/client";
import type { MyCard } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { useLoad } from "../../lib/useLoad";
import { Avatar } from "../avatar/Avatar";
import { AvatarPicker } from "../avatar/AvatarPicker";
import { ErrorText, Loading } from "../common";
import { cardPath } from "../community/OwnerName";
import { TeacherCardHeader } from "../community/TeacherCardView";

const CARD_BUTTON = "看看其他老師看到的名片";

/**
 * The top of 個人設定 (#339): her card as other teachers see it. It is read from her card page's own
 * answer and drawn by the same header, so it shows only what is saved and turned on for 其他老師.
 * Under it the count of what she shared under her name, which opens her card page; beside it
 * 換大頭貼 (the picker, which saves when she picks) and 看看其他老師看到的名片. Without a 公開名稱
 * there is no card for others yet, so it says what makes one.
 */
export function ProfileCard({ card }: { card: MyCard | null }): ReactElement {
  const { teacher, communityResourcesEnabled } = useApp();
  const pickerId = useId();
  const [picking, setPicking] = useState(false);
  const publicName = teacher?.public_name?.trim() ?? "";
  const named = publicName !== "" && card !== null;
  // Whose face it is, for screen readers, before there is a 公開名稱 to call it by.
  const ownName = publicName || teacher?.display_name?.trim() || teacher?.research_id || "";

  // Read again whenever what it shows may have changed: a save, a keyword, her 大頭貼, her name.
  // `preview`: this is not her opening her card, so the server does not log it as one.
  const version = JSON.stringify([card, publicName, teacher?.avatar_preset, teacher?.avatar_image]);
  const { data, error } = useLoad(
    () => api.community.teacher(card?.card_key ?? "", { preview: true }),
    version,
    { enabled: named, keepPrevious: true },
  );

  const changeAvatar = (
    <button
      type="button"
      className="secondary-button is-small"
      aria-expanded={picking}
      aria-controls={pickerId}
      onClick={() => setPicking((open) => !open)}
    >
      換大頭貼
    </button>
  );
  const ownAvatar = teacher?.avatar_image
    ? { image: teacher.avatar_image }
    : teacher?.avatar_preset
      ? { preset: teacher.avatar_preset }
      : null;

  return (
    <section className="profile-card" aria-label="其他老師看到的你">
      {named && data !== null ? (
        <TeacherCardHeader
          name={data.name}
          avatar={data.avatar}
          avatarSource={{ kind: "card", key: data.key }}
          profile={data.profile}
          isMine
          level={2}
          underAvatar={changeAvatar}
        />
      ) : (
        <div className="tcard-head">
          <div className="tcard-face">
            <Avatar name={ownName} avatar={ownAvatar} source={{ kind: "me" }} size="lg" className="tcard-avatar" />
            {changeAvatar}
          </div>
          {!named ? (
            <p className="profile-card-note">填了公開名稱，其他老師才看得到你。</p>
          ) : error ? (
            <ErrorText message={error} />
          ) : (
            <Loading label="載入名片…" />
          )}
        </div>
      )}

      <div className="profile-card-link">
        {named ? (
          <Link className="secondary-button" to={cardPath(card.card_key)}>
            {CARD_BUTTON}
          </Link>
        ) : (
          <button type="button" className="secondary-button" disabled>
            {CARD_BUTTON}
          </button>
        )}
      </div>

      {picking && (
        <div className="profile-card-picker" id={pickerId}>
          <AvatarPicker name={ownName} preview={false} />
        </div>
      )}

      {named && data !== null && (
        <p className="profile-card-counts">
          <Link to={cardPath(card.card_key)}>
            <strong>{data.worksheets}</strong> 份分享的學習單
          </Link>
          {communityResourcesEnabled && (
            <Link to={cardPath(card.card_key)}>
              <strong>{data.resources}</strong> 份分享的資源
            </Link>
          )}
          <span className="profile-card-whose">這是其他老師看到的你</span>
        </p>
      )}
    </section>
  );
}
