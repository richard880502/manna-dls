import { useEffect, useId, useRef, useState } from "react";
import { api } from "../../api/client";
import {
  NO_SECTIONS,
  SECTION_PICK,
  SECTION_USE,
  USE_WHOLE_PAPER,
  questionRange,
  sectionRange,
  type ExamRange,
} from "../../lib/examSections";
import { useLoad } from "../../lib/useLoad";
import { LoadError, Loading } from "../common";
import { Dialog } from "../Dialog";

/** The 大題 of one paper as a radio list: one of them is used, or the whole paper. */
export function ExamSectionList({ materialId, onChoose }: { materialId: number; onChoose: (range: ExamRange) => void }) {
  const ids = useId();
  const { data, error, reload } = useLoad(() => api.materialExam(materialId), materialId);
  const [at, setAt] = useState(0);
  const firstRef = useRef<HTMLInputElement>(null);
  const wholeRef = useRef<HTMLButtonElement>(null);
  // The list arrives after its opener: the first choice takes the focus then.
  useEffect(() => {
    if (data) (firstRef.current ?? wholeRef.current)?.focus();
  }, [data]);

  if (error) return <LoadError message={error} retry={reload} />;
  if (!data) return <Loading />;
  const sections = data.sections;
  const chosen = sections[at];
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (chosen) onChoose(sectionRange(chosen));
      }}
    >
      {sections.length === 0 ? (
        <p>{NO_SECTIONS}</p>
      ) : (
        <fieldset className="radio-rows">
          <legend className="sr-only">大題</legend>
          {sections.map((section, i) => {
            const questions = questionRange(section.first, section.last);
            return (
              // oxlint-disable-next-line react/no-array-index-key -- titles may repeat; the order is the identity
              <label key={i}>
                <input
                  ref={i === 0 ? firstRef : undefined}
                  type="radio"
                  name={`${ids}-section`}
                  checked={at === i}
                  onChange={() => setAt(i)}
                />
                <span>
                  <span>{section.title}</span>
                  {questions && <span className="meta">{questions}</span>}
                  {section.preview && (
                    <span className="meta">
                      <span className="clamp-2">{section.preview}</span>
                    </span>
                  )}
                </span>
              </label>
            );
          })}
        </fieldset>
      )}
      <div className="button-row">
        {chosen && (
          <button type="submit" className="primary-button">
            {SECTION_USE}
          </button>
        )}
        <button ref={wholeRef} type="button" className="text-link is-plain" onClick={() => onChoose(null)}>
          {USE_WHOLE_PAPER}
        </button>
      </div>
    </form>
  );
}

/** 選大題 in a dialog of its own, under the paper's title. */
export function ExamSectionDialog({
  materialId,
  title,
  returnFocus,
  onChoose,
  onClose,
}: {
  materialId: number;
  title: string;
  returnFocus?: () => HTMLElement | null;
  onChoose: (range: ExamRange) => void;
  onClose: () => void;
}) {
  const ids = useId();
  return (
    <Dialog title={SECTION_PICK} describedBy={`${ids}-paper`} returnFocus={returnFocus} onClose={onClose}>
      <p className="quiet-note" id={`${ids}-paper`}>
        {title}
      </p>
      <ExamSectionList materialId={materialId} onChoose={onChoose} />
    </Dialog>
  );
}
