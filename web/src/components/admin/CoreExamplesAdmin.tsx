import { useEffect, useId, useRef, useState, type ChangeEvent } from "react";
import { api, errorMessage } from "../../api/client";
import {
  QUESTION_IDS,
  type CoreExample,
  type CoreExampleInput,
  type CoreExampleImportResult,
  type QuestionId,
  type UnitType,
} from "../../api/types";
import { UNIT_TYPES, UNIT_TYPE_LABELS } from "../../lib/core";
import { InlineConfirm } from "../InlineConfirm";
import { ErrorText, Loading, Notice } from "../common";

/** 表單內容：新增與修改共用；修改時範例編號唯讀。 */
interface ExampleDraft {
  code: string;
  source_unit: string;
  textbook: string;
  unit_type: UnitType;
  big_idea: string;
  question_id: QuestionId;
  question_prompt: string;
  body: string;
  version_label: string;
  revised_on: string;
}

function emptyDraft(): ExampleDraft {
  return {
    code: "",
    source_unit: "",
    textbook: "",
    unit_type: "language_form",
    big_idea: "",
    question_id: "Q1",
    question_prompt: "",
    body: "",
    version_label: "",
    revised_on: "",
  };
}

function draftFrom(example: CoreExample): ExampleDraft {
  return {
    code: example.code,
    source_unit: example.source_unit,
    textbook: example.textbook,
    unit_type: example.unit_type,
    big_idea: example.big_idea,
    question_id: example.question_id,
    question_prompt: example.question_prompt,
    body: example.body,
    version_label: example.version_label,
    revised_on: example.revised_on ?? "",
  };
}

function toInput(draft: ExampleDraft): CoreExampleInput {
  return {
    code: draft.code.trim(),
    source_unit: draft.source_unit.trim(),
    textbook: draft.textbook.trim(),
    unit_type: draft.unit_type,
    big_idea: draft.big_idea.trim(),
    question_id: draft.question_id,
    question_prompt: draft.question_prompt.trim(),
    body: draft.body.trim(),
    version_label: draft.version_label.trim(),
    revised_on: draft.revised_on.trim() || null,
  };
}

/** 同一個出處單元＋教材的範例放在一組，維持 API 回來的順序。 */
interface ExampleGroup {
  key: string;
  source_unit: string;
  textbook: string;
  unit_type: UnitType;
  big_idea: string;
  examples: CoreExample[];
}

function groupExamples(examples: CoreExample[]): ExampleGroup[] {
  const groups: ExampleGroup[] = [];
  for (const example of examples) {
    const key = `${example.source_unit}\u0000${example.textbook}`;
    const last = groups[groups.length - 1];
    if (last && last.key === key) {
      last.examples.push(example);
      continue;
    }
    groups.push({
      key,
      source_unit: example.source_unit,
      textbook: example.textbook,
      unit_type: example.unit_type,
      big_idea: example.big_idea,
      examples: [example],
    });
  }
  return groups;
}

/** 範例的小字：編號・第幾版・版本說明・修改日期。 */
function metaLine(example: CoreExample): string {
  const parts = [example.code, `第 ${example.version} 版`];
  if (example.version_label) parts.push(example.version_label);
  if (example.revised_on) parts.push(example.revised_on);
  return parts.join("・");
}

/** ErrorText 保留伺服器訊息的換行。 */
function ExampleError({ message }: { message: string | null }) {
  if (!message) return null;
  return (
    <div className="core-examples-error">
      <ErrorText message={message} />
    </div>
  );
}

function ExampleForm({
  ids,
  draft,
  editing,
  busy,
  error,
  onChange,
  onCancel,
  onSubmit,
}: {
  ids: string;
  draft: ExampleDraft;
  editing: boolean;
  busy: boolean;
  error: string | null;
  onChange: (patch: Partial<ExampleDraft>) => void;
  onCancel: () => void;
  onSubmit: () => void;
}) {
  const bodyRef = useRef<HTMLTextAreaElement | null>(null);
  const codeRef = useRef<HTMLInputElement | null>(null);

  // Focus the field the teacher works on first: 範例文字 when editing, 範例編號 when adding.
  useEffect(() => {
    if (editing) bodyRef.current?.focus();
    else codeRef.current?.focus();
  }, [editing]);

  return (
    <form
      className="core-example-form"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <label className="field-label" htmlFor={`${ids}-code`}>
        範例編號
      </label>
      <input
        id={`${ids}-code`}
        ref={codeRef}
        value={draft.code}
        readOnly={editing}
        onChange={(event) => onChange({ code: event.target.value })}
      />

      <label className="field-label" htmlFor={`${ids}-source`}>
        出處單元
      </label>
      <input
        id={`${ids}-source`}
        value={draft.source_unit}
        onChange={(event) => onChange({ source_unit: event.target.value })}
      />

      <label className="field-label" htmlFor={`${ids}-textbook`}>
        教材
      </label>
      <input
        id={`${ids}-textbook`}
        value={draft.textbook}
        onChange={(event) => onChange({ textbook: event.target.value })}
      />

      <label className="field-label" htmlFor={`${ids}-type`}>
        單元類型
      </label>
      <select
        id={`${ids}-type`}
        value={draft.unit_type}
        onChange={(event) => onChange({ unit_type: event.target.value as UnitType })}
      >
        {UNIT_TYPES.map((type) => (
          <option key={type} value={type}>
            {UNIT_TYPE_LABELS[type]}
          </option>
        ))}
      </select>

      <label className="field-label" htmlFor={`${ids}-big-idea`}>
        可以遷移到新情境的重要概念
      </label>
      <textarea
        id={`${ids}-big-idea`}
        value={draft.big_idea}
        onChange={(event) => onChange({ big_idea: event.target.value })}
      />

      <label className="field-label" htmlFor={`${ids}-question`}>
        題號
      </label>
      <select
        id={`${ids}-question`}
        value={draft.question_id}
        onChange={(event) => onChange({ question_id: event.target.value as QuestionId })}
      >
        {QUESTION_IDS.map((id) => (
          <option key={id} value={id}>
            {id}
          </option>
        ))}
      </select>

      <label className="field-label" htmlFor={`${ids}-prompt`}>
        題目
      </label>
      <input
        id={`${ids}-prompt`}
        value={draft.question_prompt}
        onChange={(event) => onChange({ question_prompt: event.target.value })}
      />

      <label className="field-label" htmlFor={`${ids}-body`}>
        範例文字
      </label>
      <textarea
        id={`${ids}-body`}
        ref={bodyRef}
        rows={5}
        value={draft.body}
        onChange={(event) => onChange({ body: event.target.value })}
      />

      <label className="field-label" htmlFor={`${ids}-version`}>
        版本
      </label>
      <input
        id={`${ids}-version`}
        value={draft.version_label}
        onChange={(event) => onChange({ version_label: event.target.value })}
      />

      <label className="field-label" htmlFor={`${ids}-revised`}>
        修改日期
      </label>
      <input
        id={`${ids}-revised`}
        type="date"
        value={draft.revised_on}
        onChange={(event) => onChange({ revised_on: event.target.value })}
      />

      <div className="button-row">
        <button type="submit" className="primary-button" disabled={busy}>
          {busy ? "儲存中…" : "儲存"}
        </button>
        <button type="button" className="secondary-button" disabled={busy} onClick={onCancel}>
          取消
        </button>
      </div>
      <ExampleError message={error} />
    </form>
  );
}

export function CoreExamplesAdmin() {
  const ids = useId();
  const [examples, setExamples] = useState<CoreExample[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<CoreExample | null>(null);
  const [draft, setDraft] = useState<ExampleDraft>(emptyDraft);
  const [formError, setFormError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmCode, setConfirmCode] = useState<string | null>(null);
  const [file, setFile] = useState<File | null>(null);
  const [importBusy, setImportBusy] = useState(false);
  const [importResult, setImportResult] = useState<CoreExampleImportResult | null>(null);
  const [importError, setImportError] = useState<string | null>(null);
  const editButtons = useRef(new Map<string, HTMLButtonElement>());
  const addButtonRef = useRef<HTMLButtonElement | null>(null);
  /** Code of the example whose 修改 button should get focus after the list re-renders. */
  const focusCode = useRef<string | null>(null);
  const focusAddButton = useRef(false);

  useEffect(() => {
    let alive = true;
    api.admin.coreExamples()
      .then((value) => {
        if (!alive) return;
        setExamples(value);
        setLoadError(null);
      })
      .catch(() => { if (alive) setLoadError("載入範例庫失敗。"); });
    return () => { alive = false; };
  }, []);

  // Move focus back into the list once the form closed and the list re-rendered.
  useEffect(() => {
    if (adding || editing) return;
    if (focusCode.current !== null) {
      const code = focusCode.current;
      focusCode.current = null;
      editButtons.current.get(code)?.focus();
      return;
    }
    if (focusAddButton.current) {
      focusAddButton.current = false;
      addButtonRef.current?.focus();
    }
  });

  /** 儲存、匯入、停用之後重新載入清單。 */
  async function reload() {
    try {
      setExamples(await api.admin.coreExamples());
      setLoadError(null);
    } catch (err) {
      setLoadError(errorMessage(err));
    }
  }

  function patchDraft(patch: Partial<ExampleDraft>) {
    setDraft((current) => ({ ...current, ...patch }));
  }

  function startAdd() {
    setEditing(null);
    setAdding(true);
    setDraft(emptyDraft());
    setFormError(null);
  }

  function startEdit(example: CoreExample) {
    setAdding(false);
    setEditing(example);
    setDraft(draftFrom(example));
    setFormError(null);
  }

  function closeForm() {
    setAdding(false);
    setEditing(null);
    setFormError(null);
  }

  /** Cancel: an edit form returns focus to its 修改 button, the add form to 新增範例. */
  function cancelForm() {
    if (editing) focusCode.current = editing.code;
    else focusAddButton.current = true;
    closeForm();
  }

  async function save() {
    setSaving(true);
    setFormError(null);
    try {
      const input = toInput(draft);
      if (editing) await api.admin.updateCoreExample(editing.code, input, editing.version);
      else await api.admin.createCoreExample(input);
      closeForm();
      await reload();
      // Set after the reload so the re-rendered list already has the button to focus.
      focusCode.current = input.code;
    } catch (err) {
      setFormError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  }

  async function retire(code: string) {
    setConfirmCode(null);
    try {
      await api.admin.retireCoreExample(code);
      // Focus the neighbour of the retired example in the current list: the one after it,
      // or the one before it when it was last; 新增範例 when nothing is left.
      const list = examples ?? [];
      const index = list.findIndex((example) => example.code === code);
      const neighbour = index >= 0 ? list[index + 1] ?? list[index - 1] : undefined;
      if (neighbour) focusCode.current = neighbour.code;
      else focusAddButton.current = true;
      await reload();
    } catch (err) {
      setLoadError(errorMessage(err));
    }
  }

  function onFile(e: ChangeEvent<HTMLInputElement>) {
    setFile(e.target.files?.[0] ?? null);
    setImportResult(null);
    setImportError(null);
  }

  async function runImport(dryRun: boolean) {
    if (!file) {
      setImportError("請先選擇範例 CSV 檔案。");
      return;
    }
    setImportBusy(true);
    setImportError(null);
    setImportResult(null);
    try {
      const result = await api.admin.importCoreExamples(await file.text(), dryRun);
      setImportResult(result);
      if (!dryRun) await reload();
    } catch (err) {
      setImportError(errorMessage(err));
    } finally {
      setImportBusy(false);
    }
  }

  const groups = examples ? groupExamples(examples) : [];

  return (
    <section className="panel-card" aria-labelledby={`${ids}-heading`}>
      <h2 id={`${ids}-heading`}>CoRe 範例庫</h2>
      <p className="field-hint">「需要協助」第 2 層會顯示其他單元的範例：優先選同一種單元類型、不是老師正在寫的單元，同一份 CoRe 的八題盡量用同一個範例單元。修改範例會留下舊版本，研究端可以對到老師當時看到的版本。</p>

      <label className="field-label" htmlFor={`${ids}-csv`}>
        選擇範例 CSV
      </label>
      <input id={`${ids}-csv`} type="file" accept=".csv,text/csv" onChange={onFile} />
      <p className="field-hint">CSV（UTF-8），欄位：範例編號,出處單元,教材,單元類型,可以遷移到新情境的重要概念,題號,題目,範例文字,版本,修改日期</p>
      <div className="button-row">
        <button type="button" className="secondary-button" disabled={importBusy} onClick={() => void runImport(true)}>
          先檢查
        </button>
        <button type="button" className="primary-button" disabled={importBusy} onClick={() => void runImport(false)}>
          {importBusy ? "處理中…" : "匯入"}
        </button>
      </div>
      {importResult && (
        <Notice tone="success">
          {importResult.dry_run
            ? `檢查完成：共 ${importResult.rows} 則，會新增 ${importResult.inserted}、更新 ${importResult.updated}、不變 ${importResult.unchanged}。`
            : `已匯入：新增 ${importResult.inserted}、更新 ${importResult.updated}、不變 ${importResult.unchanged}。`}
        </Notice>
      )}
      <ExampleError message={importError} />

      <div className="button-row">
        <button type="button" className="secondary-button" ref={addButtonRef} onClick={startAdd}>
          新增範例
        </button>
      </div>

      {!examples && !loadError && <Loading />}
      <ExampleError message={loadError} />

      {examples && (
        <>
          <p className="field-hint">
            {examples.length > 0
              ? `目前有 ${examples.length} 則範例。`
              : "還沒有範例。可以匯入研究團隊的 CSV，或按「新增範例」。"}
          </p>
          {adding && (
            <ExampleForm
              ids={`${ids}-add`}
              draft={draft}
              editing={false}
              busy={saving}
              error={formError}
              onChange={patchDraft}
              onCancel={cancelForm}
              onSubmit={() => void save()}
            />
          )}
          {groups.map((group) => (
            <div key={group.key} className="core-example-group">
              <h3>{group.source_unit}</h3>
              <p className="field-hint">
                {group.textbook}・{UNIT_TYPE_LABELS[group.unit_type]}
              </p>
              <p className="field-hint">可以遷移到新情境的重要概念：{group.big_idea}</p>
              {group.examples.map((example) =>
                editing?.id === example.id ? (
                  <ExampleForm
                    key={example.id}
                    ids={`${ids}-edit-${example.id}`}
                    draft={draft}
                    editing
                    busy={saving}
                    error={formError}
                    onChange={patchDraft}
                    onCancel={cancelForm}
                    onSubmit={() => void save()}
                  />
                ) : (
                  <div key={example.id} className="core-example-row">
                    <p>
                      {example.question_id} {example.question_prompt}
                    </p>
                    <p className="core-example-body">{example.body}</p>
                    <p className="field-hint">{metaLine(example)}</p>
                    <div className="button-row">
                      <button
                        type="button"
                        className="ghost-button small-button"
                        aria-label={`修改 ${example.code}`}
                        ref={(node) => {
                          if (node) editButtons.current.set(example.code, node);
                          else editButtons.current.delete(example.code);
                        }}
                        onClick={() => startEdit(example)}>
                        修改
                      </button>
                      <InlineConfirm
                        variant="ghost"
                        triggerLabel="停用"
                        groupLabel={`停用範例 ${example.code}`}
                        question="停用後老師不會再看到這則範例，舊紀錄會保留。確定停用？"
                        confirmLabel="確定停用"
                        open={confirmCode === example.code}
                        onOpenChange={(open) => setConfirmCode(open ? example.code : null)}
                        onConfirm={() => void retire(example.code)}
                      />
                    </div>
                  </div>
                ),
              )}
            </div>
          ))}
        </>
      )}
    </section>
  );
}
