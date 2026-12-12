import type { Unit, UnitClassRef } from "../api/types";
import { useApp } from "./AppContext";

export interface ActiveClass {
  /** The classes that use this unit (empty while the unit loads). */
  classes: UnitClassRef[];
  /**
   * The class in play for this unit: the class the teacher came from when it uses this unit;
   * otherwise the unit's only class; otherwise null (several classes use it and the teacher came
   * from the library, or none uses it). It is never asked for on the page: the class is context,
   * shown once in the breadcrumb (docs/DESIGN_OVERHAUL.md, principle 6).
   */
  active: UnitClassRef | null;
  choose: (classId: number | null) => void;
}

/** The class context of a unit, lesson or 單元想法 page. */
export function useActiveClass(unit: Pick<Unit, "classes"> | null | undefined): ActiveClass {
  const { currentClassId, setCurrentClassId } = useApp();
  const classes = unit?.classes ?? [];
  const active =
    classes.find((c) => c.id === currentClassId) ?? (classes.length === 1 ? (classes[0] ?? null) : null);
  return { classes, active, choose: setCurrentClassId };
}
