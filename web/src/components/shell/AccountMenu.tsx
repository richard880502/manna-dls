import { useCallback, useId, useState } from "react";
import { Link } from "react-router";
import { useApp } from "../../context/AppContext";
import { can } from "../../lib/permissions";
import { AboutDialog } from "../about/AboutDialog";
import { Icon } from "../Icon";
import { usePopover } from "../Popover";
import { Avatar } from "../avatar/Avatar";
import type { Avatar as AvatarData } from "../../api/types";

/** What the teacher is called on screen: her 稱呼, else her research id. */
export const shownName = (t: { display_name?: string | null; research_id: string }) => t.display_name?.trim() || t.research_id;

/** The name an avatar's letter comes from, the same everywhere (#597): her 公開名稱, else her 稱呼, else her research id. */
export const avatarName = (t: { public_name?: string | null; display_name?: string | null; research_id: string }) =>
  t.public_name?.trim() || t.display_name?.trim() || t.research_id;

/**
 * The avatar at the right of the top bar: opens the account menu with a small preview of the
 * teacher's own card, the 個人設定 link, 關於蔓娜 (a pop-up), the 管理 pages the account may use, and 登出.
 * The 稱呼/姓氏 forms and the 我的名片 link moved into 個人設定 so the menu stays short and
 * everything on the card is edited in one place.
 */
export function AccountMenu() {
  const { teacher, logout } = useApp();
  const menu = usePopover();
  const { triggerRef, rootRef } = menu;
  const panelId = useId();
  // Held here, not in the panel: the menu closes when the pop-up opens.
  const [aboutOpen, setAboutOpen] = useState(false);
  const closeAbout = useCallback(() => setAboutOpen(false), []);
  const avatarButton = useCallback(() => triggerRef.current, [triggerRef]);
  if (!teacher) return null;
  const canKnowledge = can(teacher, "manage_knowledge");
  const canAdminister = can(teacher, "administer");
  const publicName = teacher.public_name?.trim() ?? "";
  const displayName = teacher.display_name?.trim() ?? "";
  // The avatar she picked for herself; the menu shows it exactly as her card does.
  const own: AvatarData | null = teacher.avatar_image
    ? { image: teacher.avatar_image }
    : teacher.avatar_preset
      ? { preset: teacher.avatar_preset }
      : null;
  const close = () => menu.close();

  return (
    <>
      <div className="account" ref={rootRef} onBlur={menu.onBlur}>
        <button
          type="button"
          ref={triggerRef}
          className="account-trigger"
          aria-expanded={menu.open}
          aria-controls={panelId}
          aria-label={`帳號選單：${shownName(teacher)}`}
          onClick={menu.toggle}
        >
          <Avatar name={avatarName(teacher)} avatar={own} source={{ kind: "me" }} size="md" className="account-avatar" />
          <span className="account-name" aria-hidden="true">
            {shownName(teacher)}
          </span>
          <Icon name="chevron" className="account-chevron" />
        </button>
        {menu.open && (
          <div className="account-panel" id={panelId}>
            <div className="account-card">
              <Avatar name={avatarName(teacher)} avatar={own} source={{ kind: "me" }} size="lg" />
              {publicName ? (
                <strong className="account-card-name">{publicName}</strong>
              ) : (
                <span className="account-card-name quiet-note">還沒有公開名稱</span>
              )}
              {displayName && <span className="account-card-sub">稱呼：{displayName}</span>}
              <span className="account-card-id">{teacher.research_id}</span>
            </div>
            <Link className="account-item" to="/settings" onClick={close}>
              <Icon name="settings" />
              個人設定
            </Link>
            <button
              type="button"
              className="account-item"
              onClick={() => {
                close();
                setAboutOpen(true);
              }}
            >
              <Icon name="sparkle" />
              關於蔓娜
            </button>
            {(canKnowledge || canAdminister) && (
              <div className="account-section">
                <p className="account-heading" id={`${panelId}-admin`}>
                  管理
                </p>
                <ul aria-labelledby={`${panelId}-admin`}>
                  {canKnowledge && (
                    <li>
                      <Link className="account-item" to="/knowledge" onClick={close}>
                        <Icon name="knowledge" />
                        知識庫
                      </Link>
                    </li>
                  )}
                  {canKnowledge && (
                    <li>
                      <Link className="account-item" to="/admin/library" onClick={close}>
                        <Icon name="sheets" />
                        教材與範本管理
                      </Link>
                    </li>
                  )}
                  {canAdminister && (
                    <li>
                      <Link className="account-item" to="/admin" onClick={close}>
                        <Icon name="admin" />
                        後台管理
                      </Link>
                    </li>
                  )}
                  {canAdminister && (
                    <li>
                      <a className="account-item" href="/dashboard">
                        <Icon name="chart" />
                        研究儀表板
                      </a>
                    </li>
                  )}
                </ul>
              </div>
            )}
            <div className="account-section">
              <button type="button" className="account-item" onClick={() => void logout()}>
                <Icon name="logout" />
                登出
              </button>
            </div>
          </div>
        )}
      </div>
      {aboutOpen && <AboutDialog onClose={closeAbout} returnFocus={avatarButton} />}
    </>
  );
}
