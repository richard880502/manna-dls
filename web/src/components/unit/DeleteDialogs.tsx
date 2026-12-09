import { api } from "../../api/client";
import type { Lesson, LessonDeletePreview, Unit, UnitDeletePreview } from "../../api/types";
import { ConfirmDeleteDialog } from "../ConfirmDeleteDialog";

/**
 * What deleting a unit takes with it, one item a line: its lessons, the worksheets linked to them,
 * 單元想法 when it was started, and the 上課紀錄 that stop showing. Empty: nothing under it.
 */
export function unitDeleteItems(unit: Pick<Unit, "core_status">, preview: UnitDeletePreview): string[] {
  const items: string[] = [];
  if (preview.lessons > 0) items.push(`${preview.lessons} 節課例`);
  if (preview.worksheets > 0) items.push(`${preview.worksheets} 份學習單`);
  if (unit.core_status !== "none") items.push("單元想法");
  if (preview.runs > 0) items.push(`${preview.runs} 次上課紀錄`);
  return items;
}

/** What deleting a lesson takes with it: its worksheets and the 上課紀錄 that stop showing. */
export function lessonDeleteItems(preview: LessonDeletePreview): string[] {
  const items: string[] = [];
  if (preview.worksheets > 0) items.push(`${preview.worksheets} 份學習單`);
  if (preview.runs > 0) items.push(`${preview.runs} 次上課紀錄`);
  return items;
}

/** 「高一 3 班、高一 7 班」 */
const classNames = (unit: Pick<Unit, "classes">) => unit.classes.map((c) => c.name).join("、");

function GoesWith({ items, none }: { items: string[]; none: string }) {
  if (items.length === 0) return <p>{none}</p>;
  return (
    <>
      <p>會一起刪除：</p>
      <ul className="library-delete-list">
        {items.map((item) => (
          <li key={item}>{item}</li>
        ))}
      </ul>
    </>
  );
}

/**
 * 刪除單元 (備課庫, 單元頁): says how many lessons, worksheets and 上課紀錄 go with it, and which
 * classes lose it, before anything is sent. `onDeleted` runs once the server has hidden it.
 */
export function DeleteUnitDialog({
  unit,
  returnFocus,
  onDeleted,
  onClose,
}: {
  unit: Unit;
  returnFocus: () => HTMLElement | null;
  onDeleted: () => void;
  onClose: () => void;
}) {
  const classes = classNames(unit);
  return (
    <ConfirmDeleteDialog<UnitDeletePreview>
      title={`刪除單元「${unit.title}」？`}
      confirmLabel="刪除單元"
      className="confirm-well library-delete"
      preview={{
        key: unit.id,
        load: () => api.unitDeletePreview(unit.id),
        describe: (preview) => (
          <>
            <GoesWith items={unitDeleteItems(unit, preview)} none="這個單元還沒有課例、學習單或單元想法。" />
            {classes && <p>也會從{classes}移除。</p>}
          </>
        ),
      }}
      note={`單元底下的課例、連到這些課例的學習單和單元想法都會一起刪除${classes ? `，也會從${classes}移除` : ""}。`}
      remove={async () => {
        await api.deleteUnit(unit.id);
        onDeleted();
      }}
      returnFocus={returnFocus}
      onClose={onClose}
    />
  );
}

/** 刪除課例 (單元頁, and a 逐步設計 lesson in 我的作品): says how many worksheets and 上課紀錄 go with it first. */
export function DeleteLessonDialog({
  lesson,
  returnFocus,
  onDeleted,
  onClose,
}: {
  lesson: Pick<Lesson, "id" | "title">;
  returnFocus: () => HTMLElement | null;
  onDeleted: () => void;
  onClose: () => void;
}) {
  return (
    <ConfirmDeleteDialog<LessonDeletePreview>
      title={`刪除課例「${lesson.title}」？`}
      confirmLabel="刪除課例"
      className="confirm-well library-delete"
      preview={{
        key: lesson.id,
        load: () => api.lessonDeletePreview(lesson.id),
        describe: (preview) => (
          <GoesWith items={lessonDeleteItems(preview)} none="這節課例還沒有學習單或上課紀錄。" />
        ),
      }}
      note="連到這節課例的學習單會一起刪除。"
      remove={async () => {
        await api.deleteLesson(lesson.id);
        onDeleted();
      }}
      returnFocus={returnFocus}
      onClose={onClose}
    />
  );
}
