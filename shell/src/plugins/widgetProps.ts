// The props a view passes to a `shell.widget` (wiki: Plugin manifest, "shell.widget"), checked
// against the widget's declaration before its worker sees them: an unknown key is dropped, and so
// is a value of the wrong type (`integer` must be an integer). Pure, so the rules are tested
// without a page.

import type { PropType } from "@bindings/PropType";
import { isRecord } from "../api/patch";

/** Why one prop was left out. */
export type DroppedProp = { key: string; why: "unknown" | "type" };

/** What crosses to the widget, and what was left out (never with its value). */
export interface CheckedProps {
  props: Record<string, unknown>;
  dropped: DroppedProp[];
}

/** Whether `value` is of the declared type. */
export function isOfType(type: PropType, value: unknown): boolean {
  switch (type) {
    case "string": return typeof value === "string";
    case "number": return typeof value === "number" && Number.isFinite(value);
    case "integer": return typeof value === "number" && Number.isInteger(value);
    case "boolean": return typeof value === "boolean";
    case "object": return isRecord(value);
    case "array": return Array.isArray(value);
    default: return false;
  }
}

/** `given` (a slot's `context`) cut down to what `declared` allows. A context that is no object gives no props. */
export function checkWidgetProps(declared: Readonly<Record<string, PropType>> | undefined, given: unknown): CheckedProps {
  const props: Record<string, unknown> = {};
  const dropped: DroppedProp[] = [];
  if (!isRecord(given)) return { props, dropped };
  for (const [key, value] of Object.entries(given)) {
    // `__proto__` is no prop: writing it would set the prototype of `props`, not a prop.
    if (key === "__proto__" || declared === undefined || !Object.hasOwn(declared, key)) {
      dropped.push({ key, why: "unknown" });
      continue;
    }
    const type = declared[key];
    if (type !== undefined && isOfType(type, value)) props[key] = value;
    else dropped.push({ key, why: "type" });
  }
  return { props, dropped };
}

/** The console warning for a dropped prop: the plugin, the widget and the prop's name, never its value. */
export function droppedPropWarning(plugin: string, widget: string, dropped: DroppedProp): string {
  const what = dropped.why === "unknown" ? "is not a prop it declares" : "is not of the type it declares";
  return `Plugin ${plugin}, widget ${widget}: prop "${dropped.key}" ${what}; dropped.`;
}
