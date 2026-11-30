import type { Capability, Teacher } from "../api/types";

/** Which features the server has made available to the signed-in teacher. */
export function can(teacher: Teacher | null | undefined, capability: Capability): boolean {
  return teacher?.capabilities.includes(capability) ?? false;
}
