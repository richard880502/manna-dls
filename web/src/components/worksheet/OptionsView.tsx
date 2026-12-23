import { TextPolishButton, WorksheetPolish } from "./TextPolish";
import { REQUEST_MAX } from "../../lib/create";
import { useEffect, useId, useRef, useState } from "react";
import { useNavigate } from "react-router";
import type { WorksheetSettings, WsOutput, WsPatternAsk } from "../../api/types";
import {
  COMPREHENSION_NO_WORD_BANK,
  OUTPUT_LABEL,
  countsTotal,
  fullCounts,
  outputOf,
  planFromSettings,
  planSummary,
  settingsFromPlan,
  type BloomPlan,
  type BloomPresetId,
} from "../../lib/bloom";
import {
  ANSWER_FORMATS,
  GENERATION_SETTINGS,
  STUDENT_TASKS,
  STUDENT_TASK_GROUPS,
  toggleIn,
} from "../../lib/worksheet";
import { hasObjectives, syncedObjectives } from "../../lib/objectives";
import { WorksheetRunProgress } from "./RunProgress";
import { CarriedFromLesson } from "./CarriedFromLesson";
import { ErrorText } from "../common";
import { LongMaterialNotice, MaterialFixButtons } from "../material/LongMaterial";
import { RETRY, isLongMaterial, usedParagraphCount } from "../../lib/longMaterial";
import { ObjectiveFields } from "../objectives/ObjectiveFields";
import { BloomSettings } from "./BloomSettings";
import { Chip } from "./Chips";
import { PictureAsks } from "./PictureAsks";
import { asksFor, picturesHint } from "../../lib/pictureAsks";
import { scrollToEl } from "../../lib/scroll";
import { TemplateOption } from "./TemplateOption";
import type { WorksheetController } from "./useWorksheet";
import { ExtraChecks, WordsBox } from "./WordFields";
import { ApproachChoice, PatternInputs, RuleFields } from "./PatternFields";
import {
  APPROACH_LABEL,
  PATTERN_LABEL,
  RULE_FOLLOWS,
  RULE_REQUIRED,
  cleanPattern,
  fullAsk,
  parseExamples,
  patternError,
  ruleError,
  ruleTooLong,
} from "../../lib/pattern";
import { EXTRAS_LABEL, WORDS_LABEL, WORDS_REQUIRED, parseWords } from "../../lib/vocab";
import { MetaList } from "../MetaList";
import { ExamSearchButton, RealExamples } from "../start/RealExamples";
import { useExamSentences } from "../start/useExamSentences";
import { EXAMS_LABEL, type ExamSearch, type ExamSubject, type PickedExample } from "../../lib/realExamples";

/** The pattern's settings while being typed: the textbook's sentences as one text. */
type TypedPattern = Omit<WsPatternAsk, "examples"> & { examples: string };

type ListField = "student_tasks" | "answer_formats" | "generation";

/** What each output makes (the contract's explore-card lines). */
const OUTPUT_HINT: Record<WsOutput, string> = {
  worksheet: "完整學習單，可以照你的版型",
  comprehension: "依 Bloom 六個層次出題，附答案與文本依據",
  tiered: "同一篇文章做成基礎／一般／進階三個版本。三個版本目標相同，差在題目用字、怎麼開始和怎麼分享。",
  vocabulary: "教你選的字：自評、猜意思、字形、搭配詞、造句到口頭分享",
  pattern: "教一個句型，從例句找規則到自己用",
};

const GENERATE_LABEL: Record<WsOutput, string> = {
  worksheet: "產生學習單",
  comprehension: "產生閱讀理解題",
  tiered: "產生差異化學習單",
  vocabulary: "產生單字學習單",
  pattern: "產生句型學習單",
};

const SHOW_OBJECTIVES = "顯示學習目標";
const OPTIONS_OBJECTIVES_HINT = "選填，一行一項，各寫一項就好。Manna 出題時會照這兩個目標，並印在學習單最上面。";

interface OptionsViewProps {
  ws: WorksheetController;
  onGenerated: () => void;
  /**
   * 回到學習單 without generating again (the worksheet already has blocks): at the top of the form
   * and beside the generate button, so 調整設定 is never a dead end.
   */
  onBack?: () => void;
  /** 修改課文 / 只選要用的段落: the page's dialogs for the library material. */
  onEditText?: () => void;
  onPickParagraphs?: () => void;
  /**
   * Why it cannot generate now, said beside the button (beside the conversation: a chat turn is
   * running, #345); null: it can.
   */
  blockedReason?: string | null;
}

/**
 * The four option blocks of the spec (§5): all multi-select, all optional, labels verbatim. The
 * one filled button generates, whatever is or is not selected.
 */
export function OptionsView({
  ws,
  onGenerated,
  onBack,
  onEditText,
  onPickParagraphs,
  blockedReason = null,
}: OptionsViewProps) {
  const ids = useId();
  const navigate = useNavigate();
  const [longSeen, setLongSeen] = useState(false);
  // The preset is not stored (only the counts are); the teacher's last pick is kept here so that
  // 自訂 stays 自訂 even while its counts happen to equal a preset's.
  const [presetChoice, setPresetChoice] = useState<BloomPresetId | null>(null);
  const state = ws.state;
  // 要教的字 as typed (null: as the settings have them). Only a list the server takes is saved.
  const [typedWords, setTypedWords] = useState<{ text: string; saved: string } | null>(null);
  /** 產生 was pressed without a word. */
  const [wordsMissing, setWordsMissing] = useState(false);
  // The pattern's boxes as typed (null: as the settings have them), saved like the words.
  const [typedPattern, setTypedPattern] = useState<{ value: TypedPattern; saved: string } | null>(null);
  /** 產生 was pressed on what cannot be sent. */
  const [patternRefused, setPatternRefused] = useState(false);
  const [examSearch, setExamSearch] = useState<ExamSearch | null>(null);
  /** 找歷屆試題 was pressed without a pattern. */
  const [searchRefused, setSearchRefused] = useState(false);
  // What the search is about, told before the state is there (hooks come first).
  const searchExams = useExamSentences(
    state?.settings.output === "pattern"
      ? { pattern: cleanPattern(typedPattern?.value.pattern ?? state.settings.pattern?.pattern ?? "") }
      : null,
    setExamSearch,
  );
  const topRef = useRef<HTMLDivElement>(null);
  const running0 = state?.running ?? false;
  // When a run starts, bring the top of the column into view only if it is scrolled out of sight.
  useEffect(() => {
    const el = topRef.current;
    if (!running0 || !el) return;
    if (el.getBoundingClientRect().top < 0) scrollToEl(el, "start");
  }, [running0]);
  if (!state) return null;
  const { settings, suggested } = state;
  const running = state.running;
  const locked = running || ws.busy;
  const fromLesson = state.lesson !== null;
  const output = outputOf(settings);
  const fullWorksheet = output === "worksheet";
  const vocabulary = output === "vocabulary";
  const savedWords = settings.words ?? [];
  const savedKey = savedWords.join("\n");
  // Words changed from elsewhere (an earlier version, another tab) replace what was typed here.
  const wordsText = typedWords && typedWords.saved === savedKey ? typedWords.text : savedKey;
  const parsedWords = parseWords(wordsText);
  const wordsError = parsedWords.error ?? (wordsMissing && parsedWords.words.length === 0 ? WORDS_REQUIRED : null);
  const sentencePattern = output === "pattern";
  /** A 單字 or 句型 sheet: none of the reading sheet's options. */
  const ownFields = vocabulary || sentencePattern;
  const savedAsk = fullAsk(settings.pattern);
  const askKey = JSON.stringify(savedAsk);
  const typedAsk =
    typedPattern && typedPattern.saved === askKey
      ? typedPattern.value
      : { ...savedAsk, examples: savedAsk.examples.join("\n") };
  const askExamples = parseExamples(typedAsk.examples);
  const derived = planFromSettings(settings);
  const plan: BloomPlan = { ...derived, preset: presetChoice ?? derived.preset };
  const countsSet = countsTotal(fullCounts(settings.bloom_counts)) > 0;
  const request = state.request;

  const setPlan = (next: BloomPlan) => {
    setPresetChoice(next.preset);
    ws.setSettings((s) => ({ ...s, ...settingsFromPlan(next) }));
  };

  const toggle = (field: ListField, value: string, order: readonly string[]) =>
    ws.setSettings((s) => ({ ...s, [field]: toggleIn(s[field], value, order) }) as WorksheetSettings);
  const chips = (field: ListField, labels: readonly string[], order: readonly string[]) => (
    <div className="ws-chips">
      {labels.map((label) => (
        <Chip
          key={label}
          label={label}
          checked={settings[field].includes(label)}
          starred={suggested[field].includes(label)}
          disabled={locked}
          onChange={() => toggle(field, label, order)}
        />
      ))}
    </div>
  );

  // A template decides its own sections, so nothing is asked about pictures with one.
  const asksPictures = !state.template && asksFor(output).length > 0;
  const asked = settings.pictures ?? [];
  // The sheet only has a warm-up when 加入暖身活動 is chosen, or when nothing at all is.
  const noWarmup =
    asked.some((a) => a.place === "warmup") &&
    settings.generation.length > 0 &&
    !settings.generation.includes("加入暖身活動");
  const picturesSection = asksPictures && (
    <section className="ws-opt" aria-labelledby={`${ids}-pictures`}>
      <h2 id={`${ids}-pictures`}>需要配圖</h2>
      <div>
        <PictureAsks
          output={output}
          value={asked}
          disabled={locked}
          onChange={(pictures) => ws.setSettings((s) => ({ ...s, pictures }))}
        />
        <p className="field-hint">{picturesHint(state.images.enabled)}</p>
        {output === "worksheet" && noWarmup && (
          <p className="field-hint" role="status">
            產生設定沒有勾「加入暖身活動」，這份學習單不會有暖身；要替暖身配圖，請一起勾選。
          </p>
        )}
      </div>
    </section>
  );

  const anySuggested =
    suggested.student_tasks.length +
      suggested.answer_formats.length +
      suggested.generation.length >
    0;

  /**
   * One of the two objective fields changed: the worksheet's objectives follow (and, given where
   * there were none, 顯示學習目標 is ticked), as the server does on save.
   */
  const setObjective = (field: "content_objective" | "language_objective", value: string) => {
    const next = { ...settings, [field]: value === "" ? null : value };
    const shown =
      !hasObjectives(settings.content_objective, settings.language_objective) &&
      hasObjectives(next.content_objective, next.language_objective) &&
      !state.template &&
      !settings.generation.includes(SHOW_OBJECTIVES);
    ws.setSettings((s) => ({
      ...s,
      [field]: next[field],
      generation: shown ? toggleIn(s.generation, SHOW_OBJECTIVES, GENERATION_SETTINGS) : s.generation,
    }));
    ws.setContent((c) => ({
      ...c,
      objectives: syncedObjectives(c.objectives, next.content_objective, next.language_objective),
    }));
  };

  // The settings stay editable; only sending them waits.
  const cannotSend = ws.busy || blockedReason !== null;
  const blocked = blockedReason ? (
    <p className="field-hint ws-gen-blocked" id={`${ids}-blocked`}>
      {blockedReason}
    </p>
  ) : null;

  const setWords = (text: string) => {
    const next = parseWords(text);
    setWordsMissing(false);
    setTypedWords({ text, saved: next.error ? savedKey : next.words.join("\n") });
    if (!next.error && next.words.join("\n") !== savedKey) ws.setSettings((s) => ({ ...s, words: next.words }));
  };

  const setPattern = (change: Partial<TypedPattern>) => {
    const value = { ...typedAsk, ...change };
    const parsed = parseExamples(value.examples);
    const next = fullAsk({
      pattern: cleanPattern(value.pattern),
      examples: parsed.examples,
      form: value.form.trim(),
      meaning: value.meaning.trim(),
      function: value.function.trim(),
      approach: value.approach,
    });
    const taken = !patternError(value.pattern) && !parsed.error && !ruleTooLong(next);
    const nextKey = JSON.stringify(next);
    setPatternRefused(false);
    setSearchRefused(false);
    setTypedPattern({ value, saved: taken ? nextKey : askKey });
    if (taken && nextKey !== askKey) {
      ws.setSettings((s) => ({
        ...s,
        pattern: next,
        // Stored picks are of the pattern so far: another one must not keep them.
        ...(s.real_examples
          ? {
              real_examples: s.real_examples.map((p: PickedExample) =>
                p.word || p.pattern !== undefined ? p : { ...p, pattern: cleanPattern(savedAsk.pattern) },
              ),
            }
          : {}),
      }));
    }
  };

  const examSubject: ExamSubject = vocabulary
    ? { words: parsedWords.words }
    : { pattern: cleanPattern(typedAsk.pattern) };

  function findExams() {
    if ("words" in examSubject) {
      if (parsedWords.error || parsedWords.words.length === 0) setWordsMissing(true);
      else void searchExams.ask({ words: parsedWords.words });
    } else if (patternError(typedAsk.pattern)) setSearchRefused(true);
    else void searchExams.ask(examSubject);
  }

  const examples = ownFields && (
    <section className="ws-opt" aria-labelledby={`${ids}-exams`}>
      <h2 id={`${ids}-exams`}>{EXAMS_LABEL}</h2>
      <div className="real-examples">
        <div className="start-go">
          <ExamSearchButton disabled={locked || searchExams.loading} onClick={findExams} />
        </div>
        <RealExamples
          subject={examSubject}
          search={examSearch}
          loading={searchExams.loading}
          picks={settings.real_examples ?? []}
          disabled={locked}
          onPicks={(real_examples) => ws.setSettings((s) => ({ ...s, real_examples }))}
        />
      </div>
    </section>
  );

  async function generate() {
    if (blockedReason !== null) return;
    if (vocabulary && (parsedWords.error || parsedWords.words.length === 0)) {
      setWordsMissing(true);
      return;
    }
    if (sentencePattern && (patternError(typedAsk.pattern) || askExamples.error || ruleError(typedAsk))) {
      setPatternRefused(true);
      return;
    }
    // What the picker shows is what is asked for: the default preset is written before it is sent.
    if (!fullWorksheet && !ownFields && !countsSet) ws.setSettings((s) => ({ ...s, ...settingsFromPlan(plan) }));
    const ok = await ws.generate();
    if (ok) onGenerated();
  }

  return (
    <div className="ws-options" ref={topRef}>
      {onBack && !running && (
        <p className="ws-options-back">
          <button type="button" className="secondary-button small-button" onClick={onBack}>
            回到學習單
          </button>
          <span className="quiet-note">不重新產生，學習單維持現在的樣子。</span>
        </p>
      )}
      {/* 進度 comes first, so it is the first thing seen once a run starts. */}
      {running && <WorksheetRunProgress state={state} onCancelled={() => void ws.refresh()} />}
      <section className="ws-opt" aria-labelledby={`${ids}-what`}>
        <h2 id={`${ids}-what`}>要做什麼</h2>
        <div>
          <p className="ws-output-now">{OUTPUT_LABEL[output]}</p>
          <p className="field-hint">{OUTPUT_HINT[output]}</p>
          {output === "comprehension" && <p className="field-hint">{COMPREHENSION_NO_WORD_BANK}</p>}
        </div>
      </section>

      {sentencePattern ? (
        <>
          <section className="ws-opt" aria-labelledby={`${ids}-pattern`}>
            <h2 id={`${ids}-pattern`}>{PATTERN_LABEL}</h2>
            <PatternInputs
              pattern={typedAsk.pattern}
              examples={typedAsk.examples}
              patternError={patternRefused || searchRefused || typedAsk.pattern.trim() ? patternError(typedAsk.pattern) : null}
              examplesError={askExamples.error}
              disabled={locked}
              onPattern={(pattern) => setPattern({ pattern })}
              onExamples={(examples) => setPattern({ examples })}
            />
          </section>
          {examples}
          <section className="ws-opt" aria-labelledby={`${ids}-rule`}>
            <h2 id={`${ids}-rule`}>規則</h2>
            <div>
              <RuleFields
                value={typedAsk}
                disabled={locked}
                onChange={({ form, meaning, function: use }) => setPattern({ form, meaning, function: use })}
              />
              <p className="field-hint">{RULE_FOLLOWS}</p>
              <ErrorText message={patternRefused && ruleError(typedAsk) ? RULE_REQUIRED : null} />
            </div>
          </section>
          <section className="ws-opt" aria-labelledby={`${ids}-approach`}>
            <h2 id={`${ids}-approach`}>{APPROACH_LABEL}</h2>
            <ApproachChoice value={typedAsk.approach} disabled={locked} onChange={(approach) => setPattern({ approach })} />
          </section>
        </>
      ) : vocabulary ? (
        <>
          <section className="ws-opt" aria-labelledby={`${ids}-words`}>
            <h2 id={`${ids}-words`}>{WORDS_LABEL}</h2>
            <div>
              <WordsBox value={wordsText} error={wordsError} disabled={locked} onChange={setWords} />
            </div>
          </section>
          {examples}
          <section className="ws-opt" aria-labelledby={`${ids}-extras`}>
            <h2 id={`${ids}-extras`}>{EXTRAS_LABEL}</h2>
            <ExtraChecks
              value={settings.word_extras ?? []}
              disabled={locked}
              onChange={(word_extras) => ws.setSettings((s) => ({ ...s, word_extras }))}
            />
          </section>
        </>
      ) : (
        <section className="ws-opt" aria-labelledby={`${ids}-goal`}>
          <h2 id={`${ids}-goal`}>學習目標</h2>
          <WorksheetPolish worksheetId={state.id} ws={ws}>
            <ObjectiveFields
              content={settings.content_objective ?? ""}
              language={settings.language_objective ?? ""}
              disabled={locked}
              hint={OPTIONS_OBJECTIVES_HINT}
              contentAction={<TextPolishButton target={{ field: "objective_setting", kind: "content" }}
                label="內容目標" value={settings.content_objective ?? ""} disabled={locked} />}
              languageAction={<TextPolishButton target={{ field: "objective_setting", kind: "language" }}
                label="語言目標" value={settings.language_objective ?? ""} disabled={locked} />}
              onContent={(value) => setObjective("content_objective", value)}
              onLanguage={(value) => setObjective("language_objective", value)}
            />
          </WorksheetPolish>
        </section>
      )}

      {!fullWorksheet && !ownFields && (
        <>
          <section className="ws-opt" aria-labelledby={`${ids}-bloom`}>
            <h2 id={`${ids}-bloom`}>Bloom 認知層次</h2>
            <BloomSettings value={plan} disabled={locked} onChange={setPlan} />
          </section>
          <section className="ws-opt" aria-labelledby={`${ids}-fmt`}>
            <h2 id={`${ids}-fmt`}>作答方式</h2>
            <div>
              {chips("answer_formats", ANSWER_FORMATS, ANSWER_FORMATS)}
              <p className="field-hint">不選：每個層次用適合它的作答方式。有選：只用選了的，而且適合那個層次的。</p>
            </div>
          </section>
          {picturesSection}
        </>
      )}

      {fullWorksheet && (
        <>
          <p className="ws-legend">
            {anySuggested && (
              <>
                有 <span className="star" aria-hidden="true" />
                <span className="sr-only">星號</span> 的是 Manna 依{fromLesson ? "課例" : "教材"}先幫你選的。
              </>
            )}
            都可以改；全部不選也能產生，Manna 會依教材判斷。
          </p>

          <section className="ws-opt" aria-labelledby={`${ids}-o1`}>
            <h2 id={`${ids}-o1`}>學生任務</h2>
            <div>
              {STUDENT_TASK_GROUPS.map((group) => (
                <div key={group.title} role="group" aria-label={group.title}>
                  <p className="ws-sub">{group.title}</p>
                  {chips("student_tasks", group.labels, STUDENT_TASKS)}
                </div>
              ))}
            </div>
          </section>

          <section className="ws-opt" aria-labelledby={`${ids}-o2`}>
            <h2 id={`${ids}-o2`}>作答方式</h2>
            {chips("answer_formats", ANSWER_FORMATS, ANSWER_FORMATS)}
          </section>

          <section className="ws-opt" aria-labelledby={`${ids}-o3`}>
            <h2 id={`${ids}-o3`}>產生設定</h2>
            <div>
              {chips("generation", GENERATION_SETTINGS, GENERATION_SETTINGS)}
            </div>
          </section>
          {picturesSection}
        </>
      )}

      {(fullWorksheet || (state.template && !ownFields)) && <TemplateOption ws={ws} locked={locked} />}

      <section className="ws-opt" aria-labelledby={`${ids}-ask`}>
        <h2 id={`${ids}-ask`}>給 Manna 的要求</h2>
        <div>
          <textarea
            rows={3}
            aria-labelledby={`${ids}-ask`}
            aria-describedby={`${ids}-ask-count`}
            maxLength={REQUEST_MAX}
            value={request}
            placeholder="例如：多一點推論題；選項不要太長"
            disabled={locked}
            onChange={(e) => ws.setRequest(e.target.value)}
          />
          <p className="field-hint ws-count" id={`${ids}-ask-count`}>
            選填：{request.length}/{REQUEST_MAX}
          </p>
        </div>
      </section>

      <CarriedFromLesson ws={ws} locked={locked} />

      {!running &&
        !longSeen &&
        !state.material.source.selected_ids &&
        isLongMaterial(usedParagraphCount(state.material.paragraphs)) && (
          <LongMaterialNotice
            paragraphs={usedParagraphCount(state.material.paragraphs)}
            disabled={cannotSend}
            onEdit={() => onEditText?.()}
            onPick={() => onPickParagraphs?.()}
            onGo={() => {
              setLongSeen(true);
              void generate();
            }}
          />
        )}

      {running ? null : fullWorksheet ? (
        <div className="ws-gen-bar">
          <label className="ws-time" htmlFor={`${ids}-minutes`}>
            預計完成時間（分鐘）
            <input
              id={`${ids}-minutes`}
              type="text"
              inputMode="numeric"
              value={settings.minutes === null ? "" : String(settings.minutes)}
              aria-describedby={`${ids}-minutes-hint`}
              disabled={locked}
              onChange={(e) => {
                const digits = e.target.value.replace(/\D/g, "").slice(0, 3);
                ws.setSettings((s) => ({ ...s, minutes: digits === "" ? null : Number(digits) }));
              }}
            />
          </label>
          <span className="quiet-note" id={`${ids}-minutes-hint`}>
            不填也可以
          </span>
          <span className="ws-grow" />
          {onBack && !running && (
            <button type="button" className="ghost-button" onClick={onBack}>
              不改了，回到學習單
            </button>
          )}
          <button
            type="button"
            className="primary-button big-button"
            disabled={cannotSend}
            aria-describedby={blocked ? `${ids}-blocked` : undefined}
            onClick={() => void generate()}
          >
            {ws.busy ? "送出中…" : GENERATE_LABEL.worksheet}
          </button>
          {blocked}
        </div>
      ) : (
        <div className="ws-gen-bar">
          {!ownFields && (
            <MetaList className="ws-summary" role="status" aria-label="這次會出" items={planSummary(plan.counts)} />
          )}
          <span className="ws-grow" />
          {onBack && !running && (
            <button type="button" className="ghost-button" onClick={onBack}>
              不改了，回到學習單
            </button>
          )}
          <button
            type="button"
            className="primary-button big-button"
            disabled={cannotSend}
            aria-describedby={blocked ? `${ids}-blocked` : undefined}
            onClick={() => void generate()}
          >
            {ws.busy ? "送出中…" : GENERATE_LABEL[output]}
          </button>
          {blocked}
        </div>
      )}
      <ErrorText message={ws.actionError} />
      {ws.actionError && (
        <MaterialFixButtons
          disabled={cannotSend}
          onBack={state.prep_session_id ? () => navigate(`/prep/${state.prep_session_id}`) : undefined}
          onEdit={onEditText}
          onPick={onPickParagraphs}
          onRetry={() => void generate()}
          retryLabel={RETRY}
        />
      )}
      <p className="quiet-note">
        {fullWorksheet
          ? "會同時產生學生版和教師版。Exit ticket 預設放在最後，之後可以關掉。"
          : ownFields
            ? "會同時產生學生版和教師版。"
            : "會同時產生學生版和教師版；教師版每一題都標出 Bloom 層次。"}
        {state.generated ? "再產生一次會換掉目前的區塊；之前的內容仍在版本紀錄裡。" : ""}
      </p>
    </div>
  );
}
