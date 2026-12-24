import type {
  CreateAnnotationRequest,
  CreateLibraryMaterialRequest,
  MaterialAnnotation,
  MaterialBrowse,
  MaterialBrowseQuery,
  ExamPaper,
  MaterialDeleted,
  MaterialDetail,
  MaterialFileLink,
  MaterialLibrary,
  TemplateBrowse,
  TemplateBrowseQuery,
  UpdateAnnotationRequest,
  UpdateLibraryMaterialRequest,
  UploadLibraryMaterialRequest,
  UploadedMaterial,
} from "./types";
import { del, downloadBlob, formOf, get, post, put, request } from "./http";

export const materialsApi = {
  // ---- 教材參考、我的教材、學習單範本（Phase 2.9 瀏覽）
  /** area=reference：知識庫的教材；area=papers：其中的試題；area=mine：我的教材。分面只依 area 與 q 計算 */
  browseMaterials: (query: MaterialBrowseQuery) => get<MaterialBrowse>("/browse/materials", query),
  /** A paper's 大題 and the files that go with it. */
  materialExam: (id: number) => get<ExamPaper>(`/materials/${id}/exam`),
  /** area=platform：平台範本（ready）；area=mine：我的範本（任何狀態） */
  browseTemplates: (query: TemplateBrowseQuery) => get<TemplateBrowse>("/browse/templates", query),
  // ---- 教材庫與註記（Phase 2.2）
  /** 自己的教材、用量與上傳限制；帶 lessonId 時只列連到那個課例的教材 */
  listLibraryMaterials: (lessonId?: number) =>
    get<MaterialLibrary>("/materials", { lesson_id: lessonId || undefined }),
  /** 我的範本：沒有範本在用的原檔（範本刪除了，或沒有做成範本），新到舊；刪除用 deleteLibraryMaterial */
  listOrphanedSamples: () =>
    get<MaterialLibrary>("/materials", { purpose: "worksheet_sample", orphaned: "true" }).then((l) => l.materials),
  getLibraryMaterial: (id: number) => get<MaterialDetail>(`/materials/${id}`),
  /** 貼上的文字會被切成幾段（和存進教材庫時同一套規則；不存、不記錄） */
  splitPreview: (text: string) => post<{ paragraph_count: number }>("/materials/split-preview", { text }),
  /** 貼上文字或加入網址 */
  createLibraryMaterial: (body: CreateLibraryMaterialRequest) => post<MaterialDetail>("/materials", body),
  /** 上傳檔案（multipart）；後端檢查副檔名、內容、大小與用量 */
  uploadLibraryMaterial: (
    file: File,
    fields: UploadLibraryMaterialRequest = {},
  ) => {
    const { title, source_note, lesson_id, purpose, read_layout } = fields;
    return request<UploadedMaterial>("POST", "/materials/upload", {
      form: formOf({ title, source_note, lesson_id, purpose, read_layout: read_layout ? "true" : undefined }, file),
    });
  },
  updateLibraryMaterial: (id: number, body: UpdateLibraryMaterialRequest) =>
    put<MaterialDetail>(`/materials/${id}`, body),
  /** 永久刪除：原檔、擷取文字、段落與註記一併刪除 */
  deleteLibraryMaterial: (id: number) => del<MaterialDeleted>(`/materials/${id}`),
  /**
   * 用 OCR 重新讀取（Phase 2.10）：202 回來時 ocr.status = "queued"。辨識中 → 409；不是上傳的 PDF
   * 或圖片 → 400；這個環境沒有開啟 OCR → 503。自己的教材，或管理員的平台教材
   */
  runMaterialOcr: (id: number) => post<MaterialDetail>(`/materials/${id}/ocr`),
  /** 給 img／audio／video 用的短時效連結（指向本站 API，不是儲存空間） */
  materialFileLink: (id: number) => post<MaterialFileLink>(`/materials/${id}/file-link`),
  /** One page of an uploaded PDF as a picture (JPEG), for looking at the original file; `signal` stops it. */
  materialPage: (id: number, page: number, signal?: AbortSignal) =>
    downloadBlob(`/materials/${id}/pages/${page}`, "page.jpg", signal),
  /** 知識庫的預覽圖：上傳的 PDF 第 1 頁或圖片，480 px 寬的 JPEG；其他教材 404 */
  materialThumbnail: (id: number) => downloadBlob(`/materials/${id}/thumbnail`, "thumbnail.jpg"),
  /** 我的備課卡片的預覽圖：學生版第 1 頁，480 px 寬的 JPEG；還在產生（409）或做不出圖時錯誤 */
  worksheetThumbnail: (id: number) => downloadBlob(`/worksheets/${id}/thumbnail`, "thumbnail.jpg"),
  listAnnotations: (materialId: number) => get<MaterialAnnotation[]>(`/materials/${materialId}/annotations`),
  createAnnotation: (materialId: number, body: CreateAnnotationRequest) =>
    post<MaterialAnnotation>(`/materials/${materialId}/annotations`, body),
  updateAnnotation: (id: number, body: UpdateAnnotationRequest) => put<MaterialAnnotation>(`/annotations/${id}`, body),
  deleteAnnotation: (id: number) => del<{ deleted: boolean }>(`/annotations/${id}`),
};
