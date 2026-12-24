import { useCallback,useEffect,useState } from "react";
import { api,errorMessage } from "../../api/client";
import type {
  ItemTrack,KnowledgeSummary
} from "../../api/types";
import { ITEM_TRACK_LABELS } from "../../lib/labels";
import { StatusSection } from "./StatusSection";
import { SemanticIndexSection } from "./SemanticIndexSection";
import { HiddenExamplesSection } from "./HiddenExamplesSection";
import { ImportSection } from "./ImportSection";
import { ItemsBrowser } from "./ItemsBrowser";
import { VocabularyBrowser } from "./VocabularyBrowser";

type ImportKey = "items" | "vocabulary";

/** 課綱條目與詞彙: what is there, the semantic index, the CSV imports and the read-only lists. */
export function CurriculumTools() {
  const [summary, setSummary] = useState<KnowledgeSummary | null>(null);
  const [summaryError, setSummaryError] = useState<string | null>(null);
  /** Only one import waits for confirmation at a time, so the page has one filled button. */
  const [pending, setPending] = useState<ImportKey | null>(null);
  /** Bumped after every change so the lists below reload. */
  const [revision, setRevision] = useState(0);

  const loadSummary = useCallback(() => {
    api.knowledge
      .summary()
      .then((s) => {
        setSummary(s);
        setSummaryError(null);
      })
      .catch((err: unknown) => setSummaryError(errorMessage(err)));
  }, []);

  useEffect(() => {
    loadSummary();
  }, [loadSummary]);

  function onChanged() {
    setPending(null);
    setRevision((r) => r + 1);
    loadSummary();
  }

  return (
    <>
      <p className="lead kb-tab-lead">
        匯入與查看 108 課綱條目和大考中心參考詞彙表。匯入前可以先預覽會變動幾筆；內容有變的條目會成為新的一版，舊的只會停用，不會刪除。
      </p>

      <StatusSection summary={summary} error={summaryError} onChanged={onChanged} />
      <SemanticIndexSection revision={revision} />
      <HiddenExamplesSection />

      <ImportSection
        title="匯入課綱條目"
        inputId="kb-items-csv"
        columns="item_code, category, school_track, title, content, source_doc, source_version, source_page（另可帶 official_code, item_kind, strand, strand_name, stage, subject, advanced, recurring, source_sha256）"
        groupLabel={(k) => ITEM_TRACK_LABELS[k as ItemTrack] ?? k}
        upload={api.knowledge.importItems}
        active={pending === "items"}
        onPreview={() => setPending("items")}
        onCancel={() => setPending(null)}
        onImported={onChanged}
      />
      <ImportSection
        title="匯入詞彙表"
        inputId="kb-vocabulary-csv"
        columns="word, headword, level, pos, kind, appendix_category, list_version, source_doc, source_page, source_sha256"
        groupLabel={(k) => (k === "appendix" ? "附錄" : `第 ${k} 級`)}
        upload={api.knowledge.importVocabulary}
        active={pending === "vocabulary"}
        onPreview={() => setPending("vocabulary")}
        onCancel={() => setPending(null)}
        onImported={onChanged}
      />

      <ItemsBrowser revision={revision} />
      <VocabularyBrowser revision={revision} />
    </>
  );
}
