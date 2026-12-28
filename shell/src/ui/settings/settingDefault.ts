// A plugin setting's default in the person's words, for its Reset to default button (SettingRow):
// On or Off for a switch, the option's title for a choice, a number with its unit, a list's items
// joined; nothing for a setting with no default or an empty one.

import type { SettingSchema } from "@bindings/SettingSchema";
import { listText } from "../../state/catalog";
import { escapeHidden } from "../../state/escapeHidden";
import { fieldKindOf, optionsOf, type SettingOption } from "../../state/pluginSettings";
import { st } from "./pluginSettingsStrings";

/** A value as text: a string as it is, anything else as JSON (a JSON value always has one); hidden characters written out. */
function asText(value: unknown): string {
  return escapeHidden(typeof value === "string" ? value : JSON.stringify(value));
}

/** A choice's title, else the value as text. */
function titleIn(options: readonly SettingOption[], value: unknown): string {
  return options.find((o) => o.value === JSON.stringify(value))?.label ?? asText(value);
}

const isEmpty = (value: unknown) => value === undefined || value === null || value === "" || (Array.isArray(value) && value.length === 0);

/** The default as words, or null when there is none to say. */
export function defaultWords(schema: SettingSchema): string | null {
  const value = schema.default;
  if (isEmpty(value)) return null;
  switch (fieldKindOf(schema)) {
    case "switch":
      return st(value === true ? "field.on" : "field.off");
    case "select":
      return titleIn(optionsOf(schema), value);
    case "number":
      return schema.unit ? st("field.withUnit", { value: asText(value), unit: schema.unit }) : asText(value);
    case "choice-list": {
      const options = schema.items ? optionsOf(schema.items) : [];
      return listText((Array.isArray(value) ? value : [value]).map((v) => titleIn(options, v)));
    }
    default:
      return Array.isArray(value) ? listText(value.map(asText)) : asText(value);
  }
}
