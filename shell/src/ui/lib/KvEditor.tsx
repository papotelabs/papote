// `ui-kv-editor`: names and values as rows (an environment, a header list), each with a remove
// button, and an Add button under them. The caller owns the rows, empty ones included: every edit
// calls back with all of them. The rows are keyed by position, so a field keeps its focus while its
// row's text changes; the view checks the rows and says what is wrong in `error`.

import { Index, createUniqueId, splitProps } from "solid-js";
import type { KvEntry } from "@papote/plugin";
import { fill } from "../../state/catalog";
import { Button, IconButton } from "./Button";
import { TextField } from "./fields";
import { FieldFrame, noteAttrs, type Notes } from "./FieldNote";
import { FORM_EN } from "./formStrings";
import { classes, type Native } from "./native";

export interface KvEditorProps extends Notes, Native<HTMLFieldSetElement> {
  label: string;
  entries: readonly KvEntry[];
  nameLabel?: string;
  valueLabel?: string;
  addLabel?: string;
  /** A remove button's name, `{name}` filled in. */
  removeLabel?: string;
  removeUnnamedLabel?: string;
  disabled?: boolean;
  /** At most this many rows. */
  max: number;
  onChange?: (entries: KvEntry[]) => void;
}

export function KvEditor(props: KvEditorProps) {
  const [own, rest] = splitProps(props, [
    "label", "entries", "nameLabel", "valueLabel", "addLabel", "removeLabel", "removeUnnamedLabel", "disabled", "max", "hint", "error", "onChange", "class",
  ]);
  const id = createUniqueId();
  let root: HTMLFieldSetElement | undefined;
  const edit = (index: number, part: keyof KvEntry, value: string) => {
    own.onChange?.(own.entries.map((e, i) => (i === index ? { ...e, [part]: value } : e)));
  };
  const add = () => {
    const at = own.entries.length;
    own.onChange?.([...own.entries, { name: "", value: "" }]);
    // The new row's name field takes the focus once drawn.
    queueMicrotask(() => { root?.querySelector<HTMLInputElement>(`[data-row="${String(at)}"] input`)?.focus(); });
  };
  const removeName = (e: KvEntry) => (e.name.trim() === "" ? (own.removeUnnamedLabel ?? FORM_EN.removeUnnamed) : fill(own.removeLabel ?? FORM_EN.remove, { name: e.name.trim() }));
  return (
    <FieldFrame id={`${id}-note`} label={own.label} hint={own.hint} error={own.error}>
      <fieldset
        {...rest}
        ref={(el) => {
          root = el;
          if (typeof rest.ref === "function") rest.ref(el);
        }}
        class={classes("ui-kv-editor m-0 flex min-inline-0 flex-col gap-2 border-0 p-0", own.class)}
        aria-label={own.label}
        {...noteAttrs(`${id}-note`, own)}
      >
        <Index each={own.entries}>
          {(entry, i) => (
            <div class="flex items-center gap-2 [&>.ui-text-field]:min-inline-0 [&>.ui-text-field]:flex-1" data-row={i}>
              <TextField
                label={own.nameLabel ?? FORM_EN.keyName}
                labelHidden
                placeholder={own.nameLabel ?? FORM_EN.keyName}
                value={entry().name}
                disabled={own.disabled}
                onInput={(v) => { edit(i, "name", v); }}
              />
              <TextField
                label={own.valueLabel ?? FORM_EN.keyValue}
                labelHidden
                placeholder={own.valueLabel ?? FORM_EN.keyValue}
                value={entry().value}
                disabled={own.disabled}
                onInput={(v) => { edit(i, "value", v); }}
              />
              <IconButton
                icon="x"
                size="small"
                label={removeName(entry())}
                disabled={own.disabled}
                onPress={() => { own.onChange?.(own.entries.filter((_, k) => k !== i)); }}
              />
            </div>
          )}
        </Index>
        <div>
          <Button size="small" emphasis="low" icon="plus" disabled={(own.disabled ?? false) || own.entries.length >= own.max} onPress={add}>
            {own.addLabel ?? FORM_EN.add}
          </Button>
        </div>
      </fieldset>
    </FieldFrame>
  );
}
