import type { Avatar, SearchItem, TeacherTag } from "./types";
import { downloadBlob, formOf, get, put, request } from "./http";

export const aboutMeApi = {
  /** 稱呼：空字串或 null 就清掉。 */
  setDisplayName: (displayName: string | null) =>
    put<{ display_name: string | null }>("/me/display-name", { display_name: displayName }),
  /** 公開名稱：空字串或 null 就清掉；用公開名稱分享的作品和名片會跟著改。 */
  setPublicName: (publicName: string | null) =>
    put<{ public_name: string | null }>("/me/public-name", { public_name: publicName }),
  /** 大頭貼：選預設圖案（null 清掉）、上傳自己的圖、讀自己上傳的圖 */
  setAvatarPreset: (preset: string | null) => put<{ avatar: Avatar | null }>("/me/avatar", { preset }),
  uploadAvatar: (file: File) => request<{ avatar: Avatar }>("POST", "/me/avatar", { form: formOf({}, file) }),
  myAvatarImage: () => downloadBlob("/me/avatar", "avatar.jpg"),
  myTags: () => get<{ tags: TeacherTag[] }>("/me/tags"),
  saveMyTags: (tags: string[]) => put<{ tags: TeacherTag[] }>("/me/tags", { tags }),
  search: (q: string, limit?: number) => get<{ items: SearchItem[] }>("/search", { q, limit }),
};
