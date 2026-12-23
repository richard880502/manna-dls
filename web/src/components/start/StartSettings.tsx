import { useState, type Dispatch, type ReactNode, type RefObject, type SetStateAction } from "react";
import type { SchoolClass, Unit, WsOutput, WsPictureAsk, WsWordExtra } from "../../api/types";
import { ExtraChecks } from "../worksheet/WordFields";
import { MANNA_DECIDES, MANNA_DECIDES_HINT } from "../../lib/pictureAsks";
import { PictureAsks } from "../worksheet/PictureAsks";
import { ErrorText } from "../common";
import { UNIT_PICK_HINT, byActivity } from "../home/UnitPick";
import { BLOOM_PRESETS, countsFor, countsLine } from "../bloom/presets";
import type { FixedPresetId } from "../../lib/bloom";
import {
  COUNT_MAX,
  COUNT_MIN,
  COUNT_RANGE_ERROR,
  FORMAT_CHOICES,
  type ReadingMode,
  type Tool,
} from "../../lib/create";
import {
  AUTO,
  BLOOM_AUTO_HINT,
  CLASS_HINT,
  CLASS_NONE,
  CLASS_NONE_HINT,
  COUNT_AUTO_HINT,
  COUNT_CHOICES,
  COUNT_OWN,
  COUNT_OWN_LABEL,
  FORMATS_AUTO_HINT,
  FORMATS_DONE,
  GRADES,
  GRADE_LABEL,
  LEVELS,
  LEVEL_HINT,
  LEVEL_LABEL,
  LEVEL_UNSET,
  SETTING_LABEL,
  SETTING_Q,
  STEP_CONFIRM,
  UNIT_NONE,
  bloomTotalLine,
  countValue as countValueLine,
  type SettingKey,
  type StudentLevel,
} from "../../lib/start";
import { StartCard, StartOption, StartOptions } from "./StartCard";

/** A Bloom preset's name on its card: here 「自動」 is the default, so 均衡 is not called 預設. */
export const presetTitle = (label: string): string => label.replace(/（預設）$/, "");

/**
 * What one card of 這次的設定 needs from the guided start: the draft's values and setters, and the
 * card's own state.
 */
export interface StartSettingsProps {
  /** The setting whose card is open (改 on 這次的設定). */
  setting: SettingKey;
  ids: string;
  headingRef: RefObject<HTMLHeadingElement | null>;
  busy: boolean;
  /** 不改了, under each card. */
  settingQuiet: ReactNode;
  /** The setting is answered: back to 最後確認. */
  settled: () => void;
  classes: SchoolClass[] | null;
  setClassPick: (classId: number | null) => void;
  /** 年級／程度 chosen so far (kept on this browser by the guided start). */
  studentLevel: StudentLevel;
  setStudentLevel: (s: StudentLevel) => void;
  mode: ReadingMode;
  count: string;
  setCount: (count: string) => void;
  /** 自己填 on the 題數 card: what is typed there, kept apart until 好了 (null: closed). */
  ownCount: string | null;
  setOwnCount: (count: string | null) => void;
  ownCountRef: RefObject<HTMLInputElement | null>;
  countError: boolean;
  setCountError: (error: boolean) => void;
  /** The total a Bloom preset is worked out from, and the 題數 chosen (null: Manna decides). */
  bloomTotal: number;
  countValue: number | null;
  setBloom: (preset: FixedPresetId | null) => void;
  genTool: Tool | null;
  /** The 題型 card's ticks, kept apart until 好了. */
  formatsDraft: string[];
  setFormatsDraft: Dispatch<SetStateAction<string[]>>;
  setFormats: (formats: string[]) => void;
  /** 需要配圖: the output it asks about, and the card's ticks, kept apart until 好了. */
  pictureOutput: WsOutput;
  picturesDraft: WsPictureAsk[];
  setPicturesDraft: (pictures: WsPictureAsk[]) => void;
  setPictures: (pictures: WsPictureAsk[]) => void;
  /** 加選活動 of a 單字學習單: the card's ticks, kept apart until 好了. */
  extrasDraft: WsWordExtra[];
  setExtrasDraft: (extras: WsWordExtra[]) => void;
  setWordExtras: (extras: WsWordExtra[]) => void;
  units: Unit[] | null;
  setUnitPick: (unitId: number | null) => void;
}

/** 年級／程度 (#568): two dropdowns, kept apart until 好了. */
function LevelCard({
  ids,
  headingRef,
  busy,
  settingQuiet,
  settled,
  studentLevel,
  setStudentLevel,
}: Pick<
  StartSettingsProps,
  "ids" | "headingRef" | "busy" | "settingQuiet" | "settled" | "studentLevel" | "setStudentLevel"
>) {
  const [draft, setDraft] = useState<StudentLevel>(studentLevel);
  return (
    <StartCard step={STEP_CONFIRM} title={SETTING_Q.level} headingRef={headingRef}>
      <form
        className="start-level"
        onSubmit={(event) => {
          event.preventDefault();
          setStudentLevel(draft);
          settled();
        }}
      >
        <label htmlFor={`${ids}-grade`}>{GRADE_LABEL}</label>
        <select
          id={`${ids}-grade`}
          value={draft.grade ?? ""}
          disabled={busy}
          onChange={(e) => setDraft((d) => ({ ...d, grade: GRADES.find((g) => g === e.target.value) ?? null }))}
        >
          <option value="">{LEVEL_UNSET}</option>
          {GRADES.map((g) => (
            <option key={g} value={g}>
              {g}
            </option>
          ))}
        </select>
        <label htmlFor={`${ids}-level`}>{LEVEL_LABEL}</label>
        <select
          id={`${ids}-level`}
          value={draft.level ?? ""}
          disabled={busy}
          onChange={(e) => setDraft((d) => ({ ...d, level: LEVELS.find((l) => l === e.target.value) ?? null }))}
        >
          <option value="">{LEVEL_UNSET}</option>
          {LEVELS.map((l) => (
            <option key={l} value={l}>
              {l}
            </option>
          ))}
        </select>
        <button type="submit" className="primary-button" disabled={busy}>
          {FORMATS_DONE}
        </button>
      </form>
      <p className="quiet-note">{LEVEL_HINT}</p>
      {settingQuiet}
    </StartCard>
  );
}

/**
 * 這次的設定 (#328): the card of one setting (班級, 年級／程度, 題數, Bloom, 題型, 需要配圖, 單元), asked on
 * 最後確認 when its 改 is pressed. One component for them all (#396), with what each needs passed in.
 */
export function StartSettings({
  setting,
  ids,
  headingRef,
  busy,
  settingQuiet,
  settled,
  classes,
  setClassPick,
  studentLevel,
  setStudentLevel,
  mode,
  count,
  setCount,
  ownCount,
  setOwnCount,
  ownCountRef,
  countError,
  setCountError,
  bloomTotal,
  countValue,
  setBloom,
  genTool,
  formatsDraft,
  setFormatsDraft,
  setFormats,
  pictureOutput,
  picturesDraft,
  setPicturesDraft,
  setPictures,
  extrasDraft,
  setExtrasDraft,
  setWordExtras,
  units,
  setUnitPick,
}: StartSettingsProps) {
  function classCard() {
    return (
      <StartCard step={STEP_CONFIRM} title={SETTING_Q.class} headingRef={headingRef}>
        <StartOptions label={SETTING_Q.class}>
          <StartOption
            title={CLASS_NONE}
            hint={CLASS_NONE_HINT}
            disabled={busy}
            onClick={() => {
              setClassPick(null);
              settled();
            }}
          />
          {(classes ?? []).map((c) => (
            <StartOption
              key={c.id}
              title={c.name}
              hint={[c.grade, c.course_label].filter(Boolean).join("・") || undefined}
              disabled={busy}
              onClick={() => {
                setClassPick(c.id);
                settled();
              }}
            />
          ))}
        </StartOptions>
        <p className="quiet-note">{CLASS_HINT}</p>
        {settingQuiet}
      </StartCard>
    );
  }

  function countCard() {
    const own = ownCount ?? "";
    const ownValue = own === "" ? null : Number(own);
    const ownOk = ownValue !== null && Number.isInteger(ownValue) && ownValue >= COUNT_MIN && ownValue <= COUNT_MAX;
    return (
      <StartCard step={STEP_CONFIRM} title={SETTING_Q.count} headingRef={headingRef}>
        <StartOptions label={SETTING_Q.count}>
          <StartOption
            title={AUTO}
            hint={COUNT_AUTO_HINT[mode]}
            disabled={busy}
            onClick={() => {
              setCount("");
              settled();
            }}
          />
          {COUNT_CHOICES.map((n) => (
            <StartOption
              key={n}
              title={countValueLine(n)}
              disabled={busy}
              onClick={() => {
                setCount(String(n));
                settled();
              }}
            />
          ))}
          {ownCount === null && (
            <StartOption title={COUNT_OWN} disabled={busy} onClick={() => setOwnCount(count)} />
          )}
        </StartOptions>
        {ownCount !== null && (
          <form
            className="start-count"
            onSubmit={(event) => {
              event.preventDefault();
              if (!ownOk) {
                setCountError(true);
                return;
              }
              setCount(String(ownValue));
              settled();
            }}
          >
            <label htmlFor={`${ids}-count`}>{COUNT_OWN_LABEL}</label>
            <input
              id={`${ids}-count`}
              type="text"
              inputMode="numeric"
              value={own}
              ref={ownCountRef}
              disabled={busy}
              aria-invalid={countError ? true : undefined}
              onChange={(e) => {
                setOwnCount(e.target.value.replace(/\D/g, "").slice(0, 2));
                setCountError(false);
              }}
            />
            <button type="submit" className="secondary-button" disabled={busy}>
              {FORMATS_DONE}
            </button>
            <ErrorText message={countError ? COUNT_RANGE_ERROR : null} />
          </form>
        )}
        {settingQuiet}
      </StartCard>
    );
  }

  function bloomCard() {
    return (
      <StartCard step={STEP_CONFIRM} title={SETTING_Q.bloom} headingRef={headingRef}>
        <StartOptions label={SETTING_Q.bloom}>
          <StartOption
            title={AUTO}
            hint={BLOOM_AUTO_HINT}
            disabled={busy}
            onClick={() => {
              setBloom(null);
              settled();
            }}
          />
          {BLOOM_PRESETS.map((p) => (
            <StartOption
              key={p.id}
              title={presetTitle(p.label)}
              hint={countsLine(countsFor(p.id, bloomTotal, null))}
              disabled={busy}
              onClick={() => {
                setBloom(p.id);
                settled();
              }}
            />
          ))}
        </StartOptions>
        <p className="quiet-note">{bloomTotalLine(bloomTotal, countValue === null)}</p>
        {settingQuiet}
      </StartCard>
    );
  }

  function formatsCard() {
    const choices = genTool ? FORMAT_CHOICES : [];
    return (
      <StartCard step={STEP_CONFIRM} title={SETTING_Q.formats} headingRef={headingRef}>
        <StartOptions label={SETTING_Q.formats}>
          <StartOption
            title={AUTO}
            hint={FORMATS_AUTO_HINT}
            disabled={busy}
            onClick={() => {
              setFormats([]);
              settled();
            }}
          />
        </StartOptions>
        <div className="format-chips" role="group" aria-label={SETTING_LABEL.formats}>
          {choices.map((f) => (
            <button
              key={f}
              type="button"
              className="chip output-chip is-small"
              aria-pressed={formatsDraft.includes(f)}
              disabled={busy}
              onClick={() =>
                setFormatsDraft((list) => (list.includes(f) ? list.filter((x) => x !== f) : [...list, f]))
              }
            >
              {f}
            </button>
          ))}
        </div>
        <div className="start-go">
          <button
            type="button"
            className="primary-button"
            disabled={busy}
            onClick={() => {
              setFormats(formatsDraft);
              settled();
            }}
          >
            {FORMATS_DONE}
          </button>
        </div>
        {settingQuiet}
      </StartCard>
    );
  }

  function picturesCard() {
    return (
      <StartCard step={STEP_CONFIRM} title={SETTING_Q.pictures} headingRef={headingRef}>
        <StartOptions label={SETTING_Q.pictures}>
          <StartOption
            title={MANNA_DECIDES}
            hint={MANNA_DECIDES_HINT}
            disabled={busy}
            onClick={() => {
              setPictures([]);
              settled();
            }}
          />
        </StartOptions>
        <PictureAsks output={pictureOutput} value={picturesDraft} onChange={setPicturesDraft} disabled={busy} />
        <div className="start-go">
          <button
            type="button"
            className="primary-button"
            disabled={busy}
            onClick={() => {
              setPictures(picturesDraft);
              settled();
            }}
          >
            {FORMATS_DONE}
          </button>
        </div>
        {settingQuiet}
      </StartCard>
    );
  }

  function extrasCard() {
    return (
      <StartCard step={STEP_CONFIRM} title={SETTING_Q.extras} headingRef={headingRef}>
        <ExtraChecks value={extrasDraft} disabled={busy} onChange={setExtrasDraft} />
        <div className="start-go">
          <button
            type="button"
            className="primary-button"
            disabled={busy}
            onClick={() => {
              setWordExtras(extrasDraft);
              settled();
            }}
          >
            {FORMATS_DONE}
          </button>
        </div>
        {settingQuiet}
      </StartCard>
    );
  }

  function unitCard() {
    return (
      <StartCard step={STEP_CONFIRM} title={SETTING_Q.unit} headingRef={headingRef}>
        <StartOptions label={SETTING_Q.unit}>
          <StartOption
            title={UNIT_NONE}
            disabled={busy}
            onClick={() => {
              setUnitPick(null);
              settled();
            }}
          />
          {byActivity(units ?? []).map((u) => (
            <StartOption
              key={u.id}
              title={u.title}
              disabled={busy}
              onClick={() => {
                setUnitPick(u.id);
                settled();
              }}
            />
          ))}
        </StartOptions>
        <p className="quiet-note">{UNIT_PICK_HINT}</p>
        {settingQuiet}
      </StartCard>
    );
  }

  return setting === "class" ? (
    classCard()
  ) : setting === "level" ? (
    <LevelCard
      ids={ids}
      headingRef={headingRef}
      busy={busy}
      settingQuiet={settingQuiet}
      settled={settled}
      studentLevel={studentLevel}
      setStudentLevel={setStudentLevel}
    />
  ) : setting === "count" ? (
    countCard()
  ) : setting === "bloom" ? (
    bloomCard()
  ) : setting === "formats" ? (
    formatsCard()
  ) : setting === "pictures" ? (
    picturesCard()
  ) : setting === "extras" ? (
    extrasCard()
  ) : (
    unitCard()
  );
}
