import { useId, useState, type ReactElement } from "react";
import { Link } from "react-router";
import { api } from "../../api/client";
import type { MyCard } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { useLoad } from "../../lib/useLoad";
import { AvatarPicker } from "../avatar/AvatarPicker";
import { ErrorText, Loading } from "../common";
import { cardPath } from "../community/OwnerName";
import { TeacherCardHeader } from "../community/TeacherCardView";
import { Icon } from "../Icon";
import { avatarName } from "../shell/AccountMenu";

/** The ids of the fields the next steps lead to: 公開名稱, 一句話介紹 and the new keyword's box. */
export type ProfileFields = { publicName: string; intro: string; keyword: string };

/** Scroll the field into the middle of the window and put the cursor in it. */
function goTo(id: string): void {
  const field = document.getElementById(id);
  if (field === null) return;
  // Optional call: the test DOM has no scrollIntoView.
  field.scrollIntoView?.({ block: "center" });
  field.focus({ preventScroll: true });
}

/**
 * The top of 個人設定 (#339, #341): her card as other teachers see it, drawn by the card page's own
 * header from the card page's own answer, so it shows only what is saved and turned on for 其他老師.
 * The 大頭貼 with its camera opens the picker (which saves when she picks); 看看我的名片 opens her
 * card page, as do the counts. Under it, a step for each thing her card still lacks (a 公開名稱, an
 * intro, a keyword), which takes her to that field. Without a 公開名稱 no other teacher sees her,
 * and the card says so.
 */
export function ProfileCard({ card, fields }: { card: MyCard | null; fields: ProfileFields }): ReactElement {
  const { teacher, communityResourcesEnabled } = useApp();
  const pickerId = useId();
  const [picking, setPicking] = useState(false);
  const publicName = teacher?.public_name?.trim() ?? "";
  const named = publicName !== "" && card !== null;
  // Whose face it is, for its letter and screen readers, before there is a 公開名稱 to call it by.
  const ownName = teacher ? avatarName(teacher) : "";

  // Read again whenever what it shows may have changed: a save, a keyword, her 大頭貼, her name.
  // `preview`: this is not her opening her card, so the server does not log it as one.
  const version = JSON.stringify([card, publicName, teacher?.avatar_preset, teacher?.avatar_image]);
  const { data, error } = useLoad(
    () => api.community.teacher(card?.card_key ?? "", { preview: true }),
    version,
    { enabled: named, keepPrevious: true },
  );
  const shown = named ? data : null;

  const ownAvatar = teacher?.avatar_image
    ? { image: teacher.avatar_image }
    : teacher?.avatar_preset
      ? { preset: teacher.avatar_preset }
      : null;

  // What her card still lacks, from what is saved: an intro or a keyword counts once it is shown to 其他老師.
  const steps: [string, string][] = [];
  if (publicName === "") steps.push([fields.publicName, "取一個公開名稱"]);
  if (card !== null && !(card.show_intro && card.intro.trim() !== "")) steps.push([fields.intro, "寫一句話介紹"]);
  if (card !== null && !card.tags.some((tag) => tag.on_card)) steps.push([fields.keyword, "加上關鍵字"]);

  return (
    <section className="profile-card" aria-label="其他老師看到的你">
      <TeacherCardHeader
        name={publicName || "還沒有公開名稱"}
        placeholder={publicName === ""}
        avatarName={shown?.name ?? ownName}
        avatar={shown ? shown.avatar : ownAvatar}
        avatarSource={shown ? { kind: "card", key: shown.key } : { kind: "me" }}
        profile={shown?.profile ?? null}
        isMine
        level={2}
        badge={
          <span className="tcard-badge">
            <Icon name="community" />
            其他老師看到的你
          </span>
        }
        action={
          named ? (
            <Link className="secondary-button" to={cardPath(card.card_key)}>
              看看我的名片
            </Link>
          ) : null
        }
        changeAvatar={{
          open: picking,
          controls: pickerId,
          onToggle: () => setPicking((open) => !open),
          picker: <AvatarPicker name={ownName} preview={false} />,
        }}
      >
        {publicName === "" && (
          <p className="tcard-lead">其他老師現在看不到你。取了公開名稱，分享作品時才會顯示名字和這張名片。</p>
        )}
        {named && data === null && (error ? <ErrorText message={error} /> : <Loading label="載入名片…" />)}
        {shown && (
          <p className="profile-card-counts">
            <Link to={cardPath(shown.key)}>
              <strong>{shown.worksheets}</strong> 份分享的學習單
            </Link>
            {communityResourcesEnabled && (
              <Link to={cardPath(shown.key)}>
                <strong>{shown.resources}</strong> 份分享的資源
              </Link>
            )}
          </p>
        )}
        {steps.length > 0 && (
          <ul className="profile-steps" aria-label="名片還可以加上">
            {steps.map(([id, label]) => (
              <li key={id}>
                <button type="button" className="profile-step" onClick={() => goTo(id)}>
                  <Icon name="plus" />
                  {label}
                </button>
              </li>
            ))}
          </ul>
        )}
      </TeacherCardHeader>
    </section>
  );
}
