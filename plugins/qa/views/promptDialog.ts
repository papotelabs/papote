// A one-field dialog: the folder to move scenarios to, a new folder's name, a folder's new name.
// Drawn while the tab holds a prompt (built again for each, like Delete's confirmation); the field
// is a combobox when it offers folders, else a text field.

import { el, type ElementNode } from "@papote/plugin/view";
import { TOAST, tell } from "./failures.ts";
import type { PromptMemo } from "./keptUi.ts";
import type { Strings } from "./strings.ts";

/** What a prompt asks and does with the answer. */
export interface Prompt {
  title: string;
  label: string;
  hint?: string;
  /** The field's start. */
  value: string;
  confirm: string;
  /** Folders offered as options (a combobox); none: a plain text field. */
  options?: readonly string[];
  /** An empty answer is taken (the top level). */
  allowEmpty?: boolean;
  /** Called with the trimmed answer once the dialog is closed. */
  submit(value: string): void;
  /** Which prompt it is, enough to open it again with what was typed (keptUi.ts). */
  memo: PromptMemo;
}

/** The dialog for `prompt`: Enter or the confirm button submits (an empty answer is told, unless allowed), Cancel or Escape `cancel`s; `typed` hears each keystroke. */
export function promptDialog(s: Strings, prompt: Prompt, cancel: () => void, accept: () => void, typedNow: (value: string) => void = () => undefined): ElementNode {
  let typed = prompt.value;
  const submit = (): void => {
    const value = typed.trim();
    if (value === "" && !prompt.allowEmpty) {
      tell(s, TOAST.folder, s.t("nameRequired"));
      return;
    }
    accept();
    prompt.submit(value);
  };
  const props = { label: prompt.label, value: prompt.value, ...(prompt.hint ? { hint: prompt.hint } : {}) };
  const handlers = { input: ({ value }: { value: string }) => { typed = value; typedNow(value); }, submit };
  const field = prompt.options
    ? el("ui-combobox", { ...props, options: prompt.options.map((value) => ({ value, icon: "folder" })) }, [], handlers)
    : el("ui-text-field", { ...props, autoFocus: true }, [], handlers);
  return el(
    "ui-form-dialog",
    { open: true, title: prompt.title, submitLabel: prompt.confirm, cancelLabel: s.t("cancel"), size: "small" },
    [field],
    { submit, close: cancel },
  );
}
