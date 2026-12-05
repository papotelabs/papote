// The editor's prompt (mockup generic/prepared-conversations-edit.html `.pc-tpl`): the template's
// text area, a bar of the place's placeholders as chips that insert `{name}` at the cursor, the
// line saying which facts the chosen place provides, and a live preview filled with sample facts
// by `expandPrompt`, as a click would fill it.

import { For, Show, createMemo } from "solid-js";
import { expandPrompt } from "../../state/prepared";
import { ALWAYS_FACTS, sampleFacts, type PlaceOption } from "../../state/preparedSettings";
import { pst } from "../../state/preparedSettingsStrings";
import { Chip, TextArea } from "../lib";
import {
  PC_ERR, PC_FACTS, PC_PH_BAR, PC_PREVIEW, PC_PREVIEW_K, PC_TPL_AREA, PC_TPL_BOX,
} from "./preparedLook";

export function PreparedPrompt(props: {
  id: string;
  value: string;
  place: PlaceOption | undefined;
  workspace: string;
  /** The `{plugin}` fact: the plugin's id, or `own`. */
  plugin: string;
  error: string | undefined;
  disabled: boolean;
  onInput: (value: string) => void;
}) {
  let area: HTMLTextAreaElement | undefined;
  const errorId = () => `${props.id}-error`;
  const names = () => [...ALWAYS_FACTS, ...(props.place?.facts ?? [])];

  /** Puts `{name}` where the cursor is (or over the selection), then the cursor after it. */
  const insert = (name: string) => {
    const text = `{${name}}`;
    const el = area;
    if (!el) {
      props.onInput(props.value + text);
      return;
    }
    const start = el.selectionStart;
    const end = el.selectionEnd;
    props.onInput(props.value.slice(0, start) + text + props.value.slice(end));
    queueMicrotask(() => {
      el.focus();
      el.setSelectionRange(start + text.length, start + text.length);
    });
  };

  const preview = createMemo(() => {
    if (props.value.trim() === "") return null;
    const expanded = expandPrompt(props.value, sampleFacts(props.value, props.workspace, props.plugin));
    return expanded.ok ? expanded.prompt : null;
  });

  return (
    <>
      <div class={PC_TPL_BOX}>
        <TextArea
          ref={(el: HTMLTextAreaElement) => { area = el; }}
          id={props.id}
          class={PC_TPL_AREA}
          rows={5}
          aria-label={pst("edit.prompt.aria")}
          aria-invalid={props.error !== undefined}
          aria-describedby={props.error !== undefined ? errorId() : undefined}
          value={props.value}
          disabled={props.disabled}
          data-field="prompt"
          onInput={(v) => { props.onInput(v); }}
        />
        <fieldset class={`m-0 min-inline-0 border-0 ${PC_PH_BAR}`} aria-label={pst("edit.insert")}>
          <span aria-hidden="true">{pst("edit.insert")}</span>
          <For each={names()}>
            {(name) => (
              <Chip
                mono
                label={`{${name}}`}
                title={pst("edit.insert.title", { name: `{${name}}` })}
                disabled={props.disabled}
                data-placeholder={name}
                onPress={() => { insert(name); }}
              />
            )}
          </For>
        </fieldset>
      </div>
      <Show when={props.error}>{(e) => <p class={PC_ERR} id={errorId()} role="alert" data-field-error="prompt">{e()}</p>}</Show>
      <div class={PC_FACTS} data-part="facts">
        <span>{pst("edit.facts")}</span>
        <span>{pst("edit.facts.always", { names: ALWAYS_FACTS.map((n) => `{${n}}`).join(", ") })}</span>
        <Show
          when={props.place?.facts}
          fallback={<Show when={props.place}>{(p) => <span>{pst("edit.facts.unknown", { place: p().label })}</span>}</Show>}
        >
          {(facts) => (
            <Show when={facts().length > 0}>
              <span>{pst("edit.facts.place", { place: props.place?.label ?? "", names: facts().map((n) => `{${n}}`).join(", ") })}</span>
            </Show>
          )}
        </Show>
      </div>
      <div class={PC_PREVIEW} data-part="preview">
        <span class={PC_PREVIEW_K}>{pst("edit.preview")}</span>
        {preview() ?? pst("edit.preview.empty")}
      </div>
    </>
  );
}
