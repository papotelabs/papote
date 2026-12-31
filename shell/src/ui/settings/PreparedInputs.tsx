// The editor's input variables (wiki: Prepared conversations › Screens › 3): one row per input
// (`input.<name>`, its label, type and default), Edit opening its editor under the row, Remove, and
// Add input, which opens the new one with the focus on its name. At most MAX_INPUTS.

import { For, Show, createEffect, createSignal, createUniqueId, untrack } from "solid-js";
import { MAX_INPUTS, defaultSummary, kindLabel, newInput, type InputErrors, type InputForm } from "../../state/preparedInputs";
import { pst } from "../../state/preparedSettingsStrings";
import { Button, IconButton } from "../lib";
import { PreparedInputEditor } from "./PreparedInputEditor";
import { PC_COLUMN, PC_INPUT_ROW, PC_INPUT_TEXT, PC_INPUTS, PC_NOTE, PC_SECTION_HEAD } from "./preparedLook";

const NO_ERRORS: InputErrors = {};
const labelOf = (input: InputForm) => (input.label.trim() === "" ? input.name : input.label);
const summaryOf = (input: InputForm) => `${kindLabel(input.type)} · ${defaultSummary(input)}`;

export function PreparedInputs(props: {
  inputs: readonly InputForm[];
  errors: Readonly<Record<string, InputErrors>>;
  disabled: boolean;
  onChange: (inputs: InputForm[]) => void;
}) {
  const uid = createUniqueId();
  const editorId = (key: string) => `pc-input-${uid}-${key}`;
  const [open, setOpen] = createSignal<string | null>(null);
  /** The inputs whose editor a fault opened: it stays open once fixed, until the person closes it. */
  const [kept, setKept] = createSignal<ReadonlySet<string>>(new Set());
  createEffect(() => {
    const faulty = Object.entries(props.errors).filter(([, e]) => Object.keys(e).length > 0).map(([k]) => k);
    const now = untrack(kept);
    if (faulty.some((k) => !now.has(k))) setKept(new Set([...now, ...faulty]));
  });
  const shownFor = (key: string) => open() === key || kept().has(key);
  const toggle = (key: string) => {
    if (!shownFor(key)) {
      setOpen(key);
      return;
    }
    if (open() === key) setOpen(null);
    setKept((s) => new Set([...s].filter((k) => k !== key)));
  };
  let add: HTMLButtonElement | undefined;
  const full = () => props.inputs.length >= MAX_INPUTS;

  const replace = (input: InputForm) => { props.onChange(props.inputs.map((i) => (i.key === input.key ? input : i))); };
  const addOne = () => {
    if (full()) return;
    const input = newInput(props.inputs);
    props.onChange([...props.inputs, input]);
    setOpen(input.key);
    queueMicrotask(() => { document.getElementById(`${editorId(input.key)}-name`)?.focus(); });
  };
  const remove = (key: string) => {
    props.onChange(props.inputs.filter((i) => i.key !== key));
    if (open() === key) setOpen(null);
    queueMicrotask(() => { add?.focus(); });
  };

  return (
    <section class={PC_COLUMN} aria-labelledby={`${uid}-h`} data-part="inputs">
      <div class={PC_SECTION_HEAD}>
        <h3 id={`${uid}-h`}>{pst("inputs.title")}</h3>
        <Button
          ref={(el: HTMLButtonElement) => { add = el; }}
          icon="plus"
          size="small"
          disabled={props.disabled || full()}
          title={full() ? pst("inputs.max", { max: MAX_INPUTS }) : undefined}
          data-action="input-add"
          onPress={addOne}
        >
          {pst("inputs.add")}
        </Button>
      </div>
      <Show when={props.inputs.length > 0} fallback={<p class={PC_NOTE}>{pst("inputs.none")}</p>}>
        <div class={PC_INPUTS} role="list" aria-label={pst("inputs.title")}>
          <For each={props.inputs}>
            {(input) => {
              const expanded = () => shownFor(input.key);
              const faulty = () => Object.keys(props.errors[input.key] ?? NO_ERRORS).length > 0;
              return (
                <div role="listitem" data-input={input.key} data-input-faulty={faulty() ? "" : undefined}>
                  <div class={PC_INPUT_ROW}>
                    <span class={PC_INPUT_TEXT} data-part="input-text">
                      <code class={faulty() ? "text-bad-text" : undefined} title={`input.${input.name}`}>input.{input.name}</code>
                      <span title={labelOf(input)}>{labelOf(input)}</span>
                      <span class="text-xs text-muted" title={summaryOf(input)}>{summaryOf(input)}</span>
                    </span>
                    <span class="flex gap-1">
                      <Button
                        size="small"
                        emphasis="low"
                        aria-expanded={expanded()}
                        aria-controls={editorId(input.key)}
                        label={pst("input.edit", { name: input.name })}
                        data-action="input-edit"
                        onPress={() => { toggle(input.key); }}
                      >
                        {pst("row.edit")}
                      </Button>
                      <IconButton icon="trash-2" label={pst("input.remove", { name: input.name })} disabled={props.disabled} data-action="input-remove" onPress={() => { remove(input.key); }} />
                    </span>
                  </div>
                  <Show when={expanded()}>
                    <PreparedInputEditor id={editorId(input.key)} input={input} errors={props.errors[input.key] ?? NO_ERRORS} disabled={props.disabled} onChange={replace} />
                  </Show>
                </div>
              );
            }}
          </For>
        </div>
      </Show>
    </section>
  );
}
