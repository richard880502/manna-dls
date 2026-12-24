import { useCallback, useEffect, useId, useRef, useState } from "react";
import { Link, Navigate, useLocation, useNavigate, useParams, useSearchParams } from "react-router";
import { api, errorMessage } from "../api/client";
import type { CreatePrepSessionRequest, ObjectiveDraftRequest } from "../api/types";
import { BloomPicker } from "../components/bloom/BloomPicker";
import { ErrorText } from "../components/common";
import { Icon } from "../components/Icon";
import { PICK_MATERIAL } from "../components/library/labels";
import { LibraryPicker, pickedOf } from "../components/library/LibraryPicker";
import { AttachDialog, MaterialChip, PrivacyReminder, choiceTitle } from "../components/material/AttachDialog";
import { NO_TEXT_LINE, materialFields, type MaterialChoice } from "../components/material/MaterialChooser";
import { WorksheetNotice, type MimicState } from "../components/material/WorksheetNotice";
import { UnitPick, pickedUnit } from "../components/home/UnitPick";
import { OncePerPage } from "../components/OncePerPage";
import { usePopover } from "../components/Popover";
import type { DraftOutcome } from "../components/objectives/ObjectiveDrafts";
import { StartDrafts, useStartFlow } from "../components/start/useStartFlow";
import { ObjectiveFields } from "../components/objectives/ObjectiveFields";
import { ClassReminder, NO_CLASS_LABEL, useActiveClasses } from "../components/prep/ContextChips";
import { Stepper } from "../components/Stepper";
import {
  SampleChooser,
  sampleFields,
  sampleName,
  templateSample,
  type Sample,
} from "../components/template/SampleChooser";
import { TemplateSelect, useReadyTemplates } from "../components/template/TemplateSelect";
import { useApp } from "../context/AppContext";
import { objectiveLines, objectiveOptions, type DraftDecision } from "../lib/objectives";
import { ocrBusyLine, ocrOpen } from "../lib/ocr";
import {
  EXEMPLAR_TEXT,
  LESSON_TEXT_HEADING,
  MATERIAL_REQUIRED,
  MIMIC_LINK,
  NEED_LESSON_TEXT,
  NEED_SAMPLE,
  SAMPLE_HEADING,
  SAMPLE_LINE,
  TOOLS,
  TOOL_BLURB,
  TOOL_CHIP,
  TOOL_FIELDS,
  TOOL_NAME,
  TOOL_SUBTITLE,
  DEFAULT_COUNT,
  FORMAT_CHOICES,
  asCreateRequest,
  isTool,
  kindOf,
  mimicPath,
  styleLine,
  type Tool,
} from "../lib/create";
import {
  DEFAULT_PRESET,
  TOTAL_MAX,
  TOTAL_MIN,
  compactCounts,
  countsFor,
  countsTotal,
  planSummary,
  type BloomPresetId,
  type FullCounts,
} from "../lib/bloom";
import { MATERIAL_TEXT_MAX } from "../lib/materials";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useLoad } from "../lib/useLoad";
import { useWorksheetActivity } from "../lib/useWorksheetActivity";

/**
 * The generator for one tool (like Eduaide's): 「來做一份 <tool ▾>」, a 內容 card (內容目標 and
 * 語言目標, the article or topic, a file or a library material instead), a 設定 card with what this
 * tool takes, and a sticky bar with the summary and 產生. Switching tools keeps what was filled in.
 *
 * 照我的學習單做 (mimic) has its own cards: 你的學習單範本 (the sample), 這節課的課文 (the same
 * article field) and 設定 (班級／程度 and the two objectives); 產生 waits for both a sample and a
 * text.
 *
 * With both objectives empty, 產生 first asks Manna to draft them (SIOP G2/G3): the drafts open
 * under the two fields as editable lines (left: adopted, edited: revised, cleared: not used) and
 * 用這組目標產生 goes on with them; 請 Manna 擬一組 opens the same panel on request, and 用這組目標
 * only fills the fields. Her choices are recorded as decisions on the draft. While the panel is
 * open the bar's 產生 is hidden, so the page has one primary button.
 */
/**
 * What the home page's 更多設定 hands over (history state): the article already attached there, the
 * unit picked and, for 照我的學習單做, the sample. The form starts filled in with them.
 */
export interface CreateCarry {
  carry?: { choice: MaterialChoice | null; sample: Sample | null; unitId?: number | null };
}

function Generator({ tool }: { tool: Tool }) {
  useDocumentTitle(TOOL_NAME[tool]);
  useWorksheetActivity(tool !== "activity");
  const ids = useId();
  const navigate = useNavigate();
  const location = useLocation();
  const [params, setParams] = useSearchParams();
  const { currentClassId } = useApp();
  const classes = useActiveClasses();
  const templates = useReadyTemplates();
  const { open: switchOpen, toggle: toggleSwitch, close: closeSwitch, rootRef: switchRoot, triggerRef: switchTrigger, onBlur: switchBlur } =
    usePopover();
  const textRef = useRef<HTMLTextAreaElement>(null);
  const pickRef = useRef<HTMLButtonElement>(null);
  const backToPick = useCallback(() => pickRef.current, []);

  const [contentObjective, setContentObjective] = useState("");
  const [languageObjective, setLanguageObjective] = useState("");
  /** The panel was opened by 請 Manna 擬一組: its primary fills the fields instead of generating. */
  const [fillMode, setFillMode] = useState(false);
  const carried = (location.state as CreateCarry | null)?.carry;
  const [text, setText] = useState(() => (carried?.choice?.way === "paste" ? carried.choice.text : ""));
  const [picked, setPicked] = useState<MaterialChoice | null>(() =>
    carried?.choice && carried.choice.way !== "paste" && carried.choice.picked ? carried.choice : null,
  );
  /** The 大題 picked of an exam paper; it counts only while that paper is the article. */
  const [range, setRange] = useState<{ materialId: number; ids: string[]; label: string } | null>(null);
  const [dialog, setDialog] = useState<"upload" | "library" | null>(null);
  /** undefined: follow the current class (if it is one of the teacher's). */
  const [classPick, setClassPick] = useState<number | null | undefined>(undefined);
  /** A teacher without the list simply is not asked. */
  const units = useLoad(api.listUnits, undefined, { optional: true }).data;
  const [unitPick, setUnitPick] = useState<number | null>(carried?.unitId ?? null);
  /** 課堂活動 makes no worksheet. */
  const asksUnit = tool !== "activity";
  const unitId = asksUnit ? pickedUnit(units, unitPick) : null;
  const [preset, setPreset] = useState<BloomPresetId>(DEFAULT_PRESET);
  const [custom, setCustom] = useState<FullCounts | null>(null);
  /** null: the default. */
  const [count, setCount] = useState<number | null>(null);
  const [formats, setFormats] = useState<string[]>([]);
  const [templateId, setTemplateId] = useState<number | null>(null);
  const [sample, setSample] = useState<Sample | null>(() => (tool === "mimic" ? (carried?.sample ?? null) : null));
  const [sampleError, setSampleError] = useState<string | null>(null);
  /** Why ?material=<id> could not fill the article slot. */
  const [materialError, setMaterialError] = useState<string | null>(null);
  /** Materials the teacher said to keep as the article (no worksheet notice for them). */
  const [keptAsText, setKeptAsText] = useState<ReadonlySet<number>>(() => new Set());

  const fields = TOOL_FIELDS[tool];
  const defaultClass = classes?.some((c) => c.id === currentClassId) ? currentClassId : null;
  const classId = classPick === undefined ? defaultClass : classPick;
  const chosenTotal = count ?? DEFAULT_COUNT;
  // 自訂 without counts of her own yet shows the default preset's.
  const counts =
    preset === "custom" ? (custom ?? countsFor(DEFAULT_PRESET, chosenTotal)) : countsFor(preset, chosenTotal);
  const total = preset === "custom" ? countsTotal(counts) : chosenTotal;
  const totalOff = fields.bloom && (total < TOTAL_MIN || total > TOTAL_MAX);

  const material = picked
    ? materialFields(picked)
    : materialFields({ way: "paste", picked: null, title: "", text });
  const mimic = tool === "mimic";
  const chosenKey = JSON.stringify([material, mimic && sample ? sampleFields(sample) : null]);
  // 產生 refused while a material is still being read is said beside the button, while the same ones are chosen.
  const flow = useStartFlow(chosenKey);
  const { busy, error, ocrBusy, needMaterial, setNeedMaterial, drafts } = flow;
  const missing = needMaterial && material === null;
  /** 照我的學習單做 waits for a sample, then for the lesson text. */
  const needed = !mimic ? null : sample === null ? NEED_SAMPLE : material === null ? NEED_LESSON_TEXT : null;
  const pickedMaterial = picked?.picked ?? null;
  const usedRange = range !== null && range.materialId === pickedMaterial?.id ? range : null;
  const worksheetLike =
    pickedMaterial?.looks_like_worksheet === true && !pickedMaterial.exam_paper && !keptAsText.has(pickedMaterial.id)
      ? pickedMaterial
      : null;

  /** Takes a handled parameter out of the address (the rest stays). */
  const setParamsRef = useRef(setParams);
  useEffect(() => {
    setParamsRef.current = setParams;
  }, [setParams]);
  const drop = useCallback((name: string) => {
    setParamsRef.current(
      (prev) => {
        const next = new URLSearchParams(prev);
        next.delete(name);
        return next;
      },
      { replace: true },
    );
  }, []);

  // 照這份的樣式做 lands here with ?sample=<material id>: that material becomes the sample (and
  // leaves the article slot), then the parameter leaves the address.
  const idParam = (name: string) => {
    const value = Number(params.get(name));
    return Number.isInteger(value) && value > 0 ? value : null;
  };
  const sampleParam = mimic ? idParam("sample") : null;
  const sampleState = (location.state as MimicState | null)?.sample;
  useEffect(() => {
    if (sampleParam === null) return undefined;
    let alive = true;
    const take = (m: { id: number; title: string }) => {
      setSample({ kind: "material", material: { id: m.id, title: m.title } });
      setSampleError(null);
      setPicked((p) => (p?.picked?.id === m.id ? null : p));
    };
    if (sampleState?.id === sampleParam) {
      take(sampleState);
      drop("sample");
      return undefined;
    }
    api
      .getLibraryMaterial(sampleParam)
      .then((m) => {
        if (!alive) return;
        // A sample still being read is fine: the server waits for its OCR.
        if (m.text_status === "ready" || ocrOpen(m.ocr)) take(m);
        else setSampleError(NO_TEXT_LINE);
        drop("sample");
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setSampleError(errorMessage(err));
        drop("sample");
      });
    return () => {
      alive = false;
    };
  }, [sampleParam, sampleState, drop]);

  // 照這個範本做 (學習單範本) lands here with ?template=<id>: that template is the sample.
  const templateParam = mimic ? idParam("template") : null;
  useEffect(() => {
    if (templateParam === null) return undefined;
    let alive = true;
    api
      .getWorksheetTemplate(templateParam)
      .then((t) => {
        if (!alive) return;
        if (t.status === "ready") {
          setSample(templateSample(t));
          setSampleError(null);
        } else {
          setSampleError("這個範本還沒準備好（Manna 還在讀，或沒有讀成功），請換一份。");
        }
        drop("template");
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setSampleError(errorMessage(err));
        drop("template");
      });
    return () => {
      alive = false;
    };
  }, [templateParam, drop]);

  // 用這篇出題 (平台教材, 我的教材) lands here with ?material=<id>: that material in the article slot.
  const materialParam = idParam("material");
  useEffect(() => {
    if (materialParam === null) return undefined;
    let alive = true;
    api
      .getLibraryMaterial(materialParam)
      .then((m) => {
        if (!alive) return;
        if (m.ocr && ocrOpen(m.ocr)) {
          setMaterialError(ocrBusyLine(m.ocr));
        } else if (m.text_status === "ready") {
          setPicked({ way: "library", picked: pickedOf(m), title: "", text: "" });
          setNeedMaterial(false);
          setMaterialError(null);
        } else {
          setMaterialError(NO_TEXT_LINE);
        }
        drop("material");
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setMaterialError(errorMessage(err));
        drop("material");
      });
    return () => {
      alive = false;
    };
  }, [materialParam, drop, setNeedMaterial]);

  function chooseSample(next: Sample | null) {
    setSample(next);
    setSampleError(null);
    // The same material cannot be both the sample and the lesson text.
    if (next?.kind === "material") setPicked((p) => (p?.picked?.id === next.material.id ? null : p));
  }

  function choosePreset(next: BloomPresetId) {
    // 自訂 starts from what the chosen preset gives now, so the teacher adjusts from there.
    if (next === "custom" && preset !== "custom") setCustom(counts);
    setPreset(next);
  }

  async function generate() {
    if (busy || totalOff || needed !== null) return;
    if (material === null) {
      setNeedMaterial(true);
      textRef.current?.focus();
      return;
    }
    // G2: no objective at all, Manna drafts them first.
    if (!contentObjective.trim() && !languageObjective.trim()) {
      await draft(false);
      return;
    }
    await send(contentObjective, languageObjective);
  }

  /**
   * Asks Manna for objectives; `fill`: for the two fields only (nothing is generated after it).
   * The 內容目標 come first; `language` asks for the 語言目標 from the 內容目標 already in the field.
   */
  async function draft(fill: boolean, language = false) {
    if (busy || drafts.state !== null) return;
    if (material === null) {
      setNeedMaterial(true);
      textRef.current?.focus();
      return;
    }
    const body: ObjectiveDraftRequest = {
      kind: kindOf(tool),
      ...material,
      ...(usedRange ? { paragraph_ids: usedRange.ids } : {}),
      ...(classId !== null ? { class_id: classId } : {}),
      ...(language ? { stage: "language" as const, content: objectiveLines(contentObjective).slice(0, 2) } : {}),
    };
    setFillMode(fill);
    const none = await flow.askDrafts(body);
    if (none && !fill) await send("", "");
  }

  /** 用這組目標: the drafts as the teacher left them go into the two fields, her choices recorded. */
  function fillFields(outcome: DraftOutcome, decisions: DraftDecision[]) {
    if (outcome.has.content) setContentObjective(outcome.content);
    if (outcome.has.language) setLanguageObjective(outcome.language);
    void flow.adopt(decisions);
  }

  /** After the drafts: the fields as the teacher left them, her choices recorded, then 產生. */
  async function adoptDrafts(outcome: DraftOutcome, decisions: DraftDecision[]) {
    setContentObjective(outcome.content);
    setLanguageObjective(outcome.language);
    await flow.adopt(decisions);
    await send(outcome.content, outcome.language);
  }

  async function send(content: string, language: string) {
    if (material === null) return;
    const options: NonNullable<CreatePrepSessionRequest["options"]> = {};
    if (fields.bloom) {
      options.bloom_counts = compactCounts(counts);
      options.question_count = total;
    }
    // In the fixed order, whatever order they were pressed in.
    const picked = FORMAT_CHOICES.filter((f) => formats.includes(f));
    if (fields.formats && picked.length > 0) options.answer_formats = picked;
    Object.assign(options, objectiveOptions(content, language));
    if (usedRange) options.paragraph_ids = usedRange.ids;

    await flow.submit(async () => {
      const session = await api.createPrepSession(
        asCreateRequest({
          kind: kindOf(tool),
          // The objectives go as objectives only; the request is the tool's label.
          request: TOOL_CHIP[kindOf(tool)],
          entry: "create",
          ...material,
          ...(classId !== null ? { class_id: classId } : {}),
          ...(unitId !== null ? { unit_id: unitId } : {}),
          ...(fields.template && templateId !== null ? { template_id: templateId } : {}),
          ...(mimic && sample ? sampleFields(sample) : {}),
          ...(Object.keys(options).length > 0 ? { options } : {}),
        }),
      );
      navigate(`/prep/${session.id}`);
    });
  }

  const summary = mimic
    ? [sample ? styleLine(sampleName(sample)) : null, needed].filter(Boolean).join("，")
    : fields.bloom
      ? planSummary(counts).join("，")
      : `${TOOL_NAME[tool]}：${TOOL_BLURB[tool]}`;

  // Writing her own objectives closes Manna's drafts. The panel opens right under the fields.
  const objectiveField = (
    <>
      <ObjectiveFields
        content={contentObjective}
        language={languageObjective}
        disabled={busy}
        onAsk={() => void draft(true)}
        onAskLanguage={() => void draft(true, true)}
        onContent={(value) => {
          setContentObjective(value);
          if (drafts.state) drafts.close();
        }}
        onLanguage={(value) => {
          setLanguageObjective(value);
          if (drafts.state) drafts.close();
        }}
      />
      <StartDrafts
        flow={flow}
        embedded
        fill={fillMode}
        onUse={(outcome, decisions) => (fillMode ? fillFields(outcome, decisions) : void adoptDrafts(outcome, decisions))}
        onSkip={() => {
          if (!fillMode) void send("", "");
        }}
      />
    </>
  );

  const exemplarButton = (
    <button
      type="button"
      className="text-link is-plain exemplar-button"
      disabled={busy}
      onClick={() => {
        setPicked(null);
        setText(EXEMPLAR_TEXT);
        setNeedMaterial(false);
      }}
    >
      用範例試試
    </button>
  );

  // The article (or topic): pasted text, or a file or library material as a chip instead.
  const articleField = (
    <>
      <div className={`compose-card is-text${missing ? " is-missing" : ""}`}>
        {picked ? (
          <div className="prompt-chips">
            <MaterialChip title={choiceTitle(picked)} meta={usedRange?.label} disabled={busy} onRemove={() => setPicked(null)} />
          </div>
        ) : (
          <textarea
            id={`${ids}-text`}
            ref={textRef}
            className="prompt-input is-article"
            rows={8}
            lang="en"
            maxLength={MATERIAL_TEXT_MAX}
            value={text}
            disabled={busy}
            placeholder="貼上課文或文章；段落之間空一行。"
            aria-labelledby={mimic ? `${ids}-lesson` : undefined}
            aria-describedby={`${ids}-count${missing ? ` ${ids}-missing` : ""}`}
            aria-invalid={missing || undefined}
            onChange={(e) => setText(e.target.value)}
          />
        )}
        <div className="prompt-toolbar">
          <button type="button" className="tool-button" disabled={busy} onClick={() => setDialog("upload")}>
            <Icon name="upload" />
            上傳檔案
          </button>
          <button
            ref={pickRef}
            type="button"
            className="tool-button"
            aria-haspopup="dialog"
            disabled={busy}
            onClick={() => setDialog("library")}
          >
            <Icon name="library" />
            {PICK_MATERIAL}
          </button>
          {!picked && (
            <span className="prompt-counter" id={`${ids}-count`}>
              {text.length}/{MATERIAL_TEXT_MAX}
            </span>
          )}
        </div>
      </div>
      {missing && (
        <p className="error-text" role="alert" id={`${ids}-missing`}>
          {MATERIAL_REQUIRED}
        </p>
      )}
      <ErrorText message={materialError} />
      {worksheetLike && (
        <WorksheetNotice
          disabled={busy}
          onUse={() => {
            const state: MimicState = { sample: { id: worksheetLike.id, title: worksheetLike.title } };
            navigate(mimicPath(worksheetLike.id), { state });
          }}
          onKeep={() => setKeptAsText((kept) => new Set(kept).add(worksheetLike.id))}
        />
      )}
      {/* On 照我的學習單做 the reminder sits with the sample, where the upload is. */}
      {dialog === null && !mimic && <PrivacyReminder />}
    </>
  );

  const classField = (
    <div className="create-field">
      <label className="field-label" htmlFor={`${ids}-class`}>
        班級／程度
      </label>
      <select
        id={`${ids}-class`}
        className="create-select"
        value={classId === null ? "" : String(classId)}
        disabled={busy}
        onChange={(e) => setClassPick(e.target.value === "" ? null : Number(e.target.value))}
      >
        <option value="">{NO_CLASS_LABEL}</option>
        {(classes ?? []).map((c) => (
          <option key={c.id} value={c.id}>
            {c.name}
          </option>
        ))}
      </select>
      <ClassReminder
        classes={classes}
        classId={classId}
        disabled={busy}
        onPick={() => document.getElementById(`${ids}-class`)?.focus()}
      />
    </div>
  );

  return (
    <OncePerPage>
      <div className="create-head">
        <div className="create-title popover-root" ref={switchRoot} onBlur={switchBlur}>
          <h1>
            {!mimic && "來做一份 "}
            <button
              ref={switchTrigger}
              type="button"
              className="tool-switch"
              aria-expanded={switchOpen}
              aria-controls={`${ids}-tools`}
              onClick={toggleSwitch}
            >
              {TOOL_NAME[tool]}
              <Icon name="chevron" />
            </button>
          </h1>
          {switchOpen && (
            <div className="popover is-tools" id={`${ids}-tools`} role="group" aria-label="換一種">
              {TOOLS.map((t) => (
                <Link
                  key={t}
                  className="popover-item"
                  to={`/create/${t}`}
                  aria-current={t === tool ? "page" : undefined}
                  onClick={closeSwitch}
                >
                  <Icon name={t} />
                  {TOOL_NAME[t]}
                </Link>
              ))}
            </div>
          )}
        </div>
        <p className="lead">{TOOL_SUBTITLE[tool]}</p>
      </div>

      {mimic ? (
        <>
          <section className="create-card" aria-labelledby={`${ids}-sample`}>
            <h2 id={`${ids}-sample`}>{SAMPLE_HEADING}</h2>
            <SampleChooser sample={sample} disabled={busy} onChange={chooseSample} />
            <ErrorText message={sampleError} />
            <p className="field-hint sample-line">{SAMPLE_LINE}</p>
            {dialog === null && <PrivacyReminder />}
          </section>

          <section className="create-card" aria-labelledby={`${ids}-lesson`}>
            <div className="create-card-head">
              <h2 id={`${ids}-lesson`}>{LESSON_TEXT_HEADING}</h2>
              {exemplarButton}
            </div>
            <div className="create-field">{articleField}</div>
          </section>
        </>
      ) : (
        <section className="create-card" aria-labelledby={`${ids}-content`}>
          <div className="create-card-head">
            <h2 id={`${ids}-content`}>內容</h2>
            {exemplarButton}
          </div>

          {objectiveField}

          <label className="field-label" htmlFor={`${ids}-text`}>
            文章或主題
          </label>
          {articleField}
        </section>
      )}

      <section className="create-card" aria-labelledby={`${ids}-settings`}>
        <h2 id={`${ids}-settings`}>設定</h2>

        {classField}

        {asksUnit && <UnitPick units={units} value={unitId} disabled={busy} onChange={setUnitPick} />}

        {mimic && <div className="create-field">{objectiveField}</div>}

        {fields.bloom && (
          <div className="create-field">
            <span className="field-label" id={`${ids}-count-label`}>
              題數
            </span>
            {preset === "custom" ? (
              <p className="field-hint">依下面每個層次的題數合計：{total} 題</p>
            ) : (
              <Stepper label="題數" value={chosenTotal} min={TOTAL_MIN} max={TOTAL_MAX} disabled={busy} onChange={setCount} />
            )}
          </div>
        )}

        {fields.bloom && (
          <BloomPicker
            preset={preset}
            custom={counts}
            disabled={busy}
            onPreset={choosePreset}
            onCustom={(next) => setCustom(next)}
          />
        )}

        {fields.formats && (
          <fieldset className="create-field" disabled={busy}>
            <legend className="field-label">題型</legend>
            <div className="format-chips">
              {FORMAT_CHOICES.map((f) => (
                <button
                  key={f}
                  type="button"
                  className="chip output-chip is-small"
                  aria-pressed={formats.includes(f)}
                  onClick={() => setFormats((list) => (list.includes(f) ? list.filter((x) => x !== f) : [...list, f]))}
                >
                  {f}
                </button>
              ))}
            </div>
            <p className="field-hint">
              {(() => {
                const n = FORMAT_CHOICES.filter((f) => formats.includes(f)).length;
                return n === 0 ? "沒有選：自動（依每個層次適合的題型）" : `已選 ${n} 種`;
              })()}
            </p>
          </fieldset>
        )}

        {fields.template && (
          <div className="create-field">
            {templates && templates.length > 0 ? (
              <>
                <label className="field-label" htmlFor={`${ids}-template`}>
                  版型
                </label>
                <TemplateSelect
                  id={`${ids}-template`}
                  templates={templates}
                  value={templateId}
                  disabled={busy}
                  onChange={setTemplateId}
                />
              </>
            ) : (
              <p className="field-hint">
                還沒有版型。可以在 <Link to="/templates?tab=mine">學習單範本</Link> 上傳一份你的學習單。
              </p>
            )}
            <p className="field-hint mimic-link">
              <Link to="/create/mimic">{MIMIC_LINK}</Link>
            </p>
          </div>
        )}
      </section>

      <ErrorText message={error} />

      <div className="create-bar">
        <p className="create-summary" id={`${ids}-summary`} aria-live="polite">
          {summary}
        </p>
        {ocrBusy && (
          <p className="error-text create-bar-alert" id={`${ids}-ocr`} role="alert">
            {ocrBusy}
          </p>
        )}
        {drafts.state === null && (
          <button
            type="button"
            className="primary-button"
            disabled={busy || totalOff || needed !== null}
            aria-describedby={needed ? `${ids}-summary` : ocrBusy ? `${ids}-ocr` : undefined}
            onClick={() => void generate()}
          >
            {busy ? "產生中…" : "產生"}
          </button>
        )}
      </div>

      {dialog === "upload" && (
        <AttachDialog
          way="upload"
          onClose={() => setDialog(null)}
          onChoice={(next) => {
            setPicked(next);
            setNeedMaterial(false);
            setMaterialError(null);
            setDialog(null);
          }}
        />
      )}
      {dialog === "library" && (
        <LibraryPicker
          kind="material"
          returnFocus={backToPick}
          onClose={() => setDialog(null)}
          onPickMaterial={(card, next) => {
            setPicked({ way: "library", picked: pickedOf(card), title: "", text: "" });
            setRange(next ? { materialId: card.id, ...next } : null);
            setNeedMaterial(false);
            setMaterialError(null);
            setDialog(null);
          }}
        />
      )}
    </OncePerPage>
  );
}

/** /create/:tool. An unknown tool opens 閱讀理解題. */
export function CreatePage() {
  const { tool } = useParams();
  if (!isTool(tool)) return <Navigate to="/create/comprehension" replace />;
  return <Generator tool={tool} />;
}
