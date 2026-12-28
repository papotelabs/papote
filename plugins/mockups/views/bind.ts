// The words of a locale and the backend client worded with them: what a view binds at start and again when the language changes.

import { Backend } from "./data.ts";
import { words, type Words } from "./strings.ts";

export function bindLocale(locale: string): { w: Words; backend: Backend } {
  const w = words(locale);
  return { w, backend: new Backend(w.t("answerUnreadable")) };
}
