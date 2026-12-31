// The editor's prompt (mockup 3, 3b): the template's text area, an Insert menu (Papote variables,
// the facts of the chosen places, the inputs, an environment variable, Blocks and common filters,
// with a note on `{%- -%}`), the error the core reported for the template with its line, and the
// env variables the template uses. The core renders and checks the template (`prepared.render`,
// `prepared.set`); this draws what it answered.

import type { PresetInput } from "@bindings/PresetInput";
import { For, Show, createMemo, createSignal } from "solid-js";
import { type PlaceOption } from "../../state/preparedSettings";
import { pst } from "../../state/preparedSettingsStrings";
import {
  BLOCKS, FILTERS, envNamesOf, factSnippets, papoteSnippets, type Snippet, type TemplateFault,
} from "../../state/preparedTemplate";
import { Button, Menu, MenuDivider, MenuGroup, MenuItem, Panel, TextArea } from "../lib";
import { PC_ERR, PC_NOTE, PC_PH_BAR, PC_TPL_AREA, PC_TPL_BOX } from "./preparedLook";

export type { TemplateFault };

/** The offset of the start of line `line` (from 1) in `text`; the end when the text has fewer. */
export function lineStart(text: string, line: number): number {
  let at = 0;
  for (let n = 1; n < line; n += 1) {
    const next = text.indexOf("\n", at);
    if (next < 0) return text.length;
    at = next + 1;
  }
  return at;
}

export function PreparedPrompt(props: {
  id: string;
  value: string;
  /** The places chosen, for the facts the Insert menu lists. */
  places: readonly PlaceOption[];
  inputs: readonly PresetInput[];
  /** A prompt still in the old `{fact}` syntax cannot take variables or blocks. */
  legacy: boolean;
  /** Only the person's own presets may use env variables. */
  own: boolean;
  error: string | undefined;
  /** The template error the core reported for this text; cleared by the next change. */
  fault: TemplateFault | null;
  disabled: boolean;
  onInput: (value: string) => void;
}) {
  let area: HTMLTextAreaElement | undefined;
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLElement>();
  const errorId = () => `${props.id}-error`;
  const env = createMemo(() => envNamesOf(props.value));

  /** Puts `text` where the cursor is (or over the selection), then the cursor after it. */
  const insert = (text: string) => {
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
  const goTo = (line: number) => {
    const el = area;
    if (!el) return;
    const at = lineStart(props.value, line);
    el.focus();
    el.setSelectionRange(at, at);
  };
  const factLabel = (s: Snippet) => (s.partial === true ? pst("edit.insert.fact.partial", { name: s.key }) : s.key);
  const item = (label: string, text: string, key: string) => (
    <MenuItem label={label} data-insert={key} onSelect={() => { setOpen(false); insert(text); }} />
  );
  return (
    <>
      <div class={PC_TPL_BOX}>
        <TextArea
          ref={(el: HTMLTextAreaElement) => { area = el; }}
          id={props.id}
          class={PC_TPL_AREA}
          rows={8}
          aria-label={pst("edit.prompt.aria")}
          aria-invalid={props.error !== undefined || props.fault !== null}
          aria-describedby={props.error !== undefined ? errorId() : undefined}
          value={props.value}
          disabled={props.disabled}
          data-field="prompt"
          onInput={(v) => { props.onInput(v); }}
        />
        <div class={PC_PH_BAR}>
          <Button size="small" icon="chevron-down" disabled={props.disabled || props.legacy} ref={setAnchor} aria-haspopup="menu" data-action="prompt-insert" onPress={() => { setOpen(!open()); }}>
            {pst("edit.insert")}
          </Button>
          <span>{pst("edit.insert.whitespace")}</span>
        </div>
        <Menu open={open()} anchor={anchor()} label={pst("edit.insert")} onClose={() => { setOpen(false); }}>
          <MenuGroup label={pst("edit.insert.papote")}>
            <For each={papoteSnippets()}>{(s) => item(s.text, s.text, `papote.${s.key}`)}</For>
          </MenuGroup>
          <MenuDivider />
          <MenuGroup label={pst("edit.insert.facts")}>
            <For each={factSnippets(props.places)}>{(s) => item(factLabel(s), s.text, `fact.${s.key}`)}</For>
          </MenuGroup>
          <Show when={props.inputs.length > 0}>
            <MenuDivider />
            <MenuGroup label={pst("edit.insert.inputs")}>
              <For each={props.inputs}>{(i) => item(`input.${i.name}`, `{{ input.${i.name} }}`, `input.${i.name}`)}</For>
            </MenuGroup>
          </Show>
          <Show when={props.own}>
            <MenuDivider />
            {item(pst("edit.insert.env"), "{{ env.NAME }}", "env")}
          </Show>
          <MenuDivider />
          <MenuGroup label={pst("edit.insert.blocks")}>
            <For each={BLOCKS}>{(s) => item(pst(`block.${s.key as "if" | "ifelse" | "for" | "raw"}`), s.text, `block.${s.key}`)}</For>
          </MenuGroup>
          <MenuDivider />
          <MenuGroup label={pst("edit.insert.filters")}>
            <For each={FILTERS}>{(s) => item(pst(`filter.${s.key as "default" | "upper" | "lower" | "trim" | "join" | "length"}`), s.text, `filter.${s.key}`)}</For>
          </MenuGroup>
        </Menu>
      </div>
      <Show when={props.error}>{(e) => <p class={PC_ERR} id={errorId()} data-field-error="prompt">{e()}</p>}</Show>
      <Show when={props.legacy}>
        <p class={PC_NOTE} data-part="legacy">{pst("edit.prompt.legacy", { name: "{fact}" })}</p>
      </Show>
      <Show when={props.fault}>
        {(f) => (
          <Panel tone="danger" data-part="template-error">
            <div class="flex flex-col gap-1 p-3">
              <b class="text-sm">{f().line === null ? pst("tpl.error.noline") : pst("tpl.error", { line: f().line ?? 0 })}</b>
              <p class="m-0 text-xs">{f().message}</p>
              <p class={PC_NOTE}>{pst("tpl.error.note")}</p>
              <Show when={f().line}>
                {(line) => (
                  <div><Button size="small" data-action="prompt-goto" onPress={() => { goTo(line()); }}>{pst("tpl.goto", { line: line() })}</Button></div>
                )}
              </Show>
            </div>
          </Panel>
        )}
      </Show>
      <Show when={env().length > 0}>
        <Panel tone="warning" data-part="env-used">
          <div class="flex flex-col gap-1 p-3">
            <b class="text-sm">{env().length === 1 ? pst("env.used.one", { names: env().join(", ") }) : pst("env.used", { count: env().length, names: env().join(", ") })}</b>
            <p class="m-0 text-xs">{props.own ? pst("env.note") : pst("env.plugin", { names: env().join(", ") })}</p>
          </div>
        </Panel>
      </Show>
    </>
  );
}
