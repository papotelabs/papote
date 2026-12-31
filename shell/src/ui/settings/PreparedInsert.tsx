// The prompt's Insert bar (wiki: Prepared conversations › Screens › 3): Place fact (the facts the
// chosen places share, the others marked), Papote variable, Environment variable (the person's own
// presets only; its name is asked), Input, Block (with the `{%- -%}` hint) and Filter. Each puts its
// text at the cursor, around the selection where that makes sense (preparedInsert.ts), and gives
// the focus back to the template, its new text selected or the caret after it.

import { For, Show, createSignal, type JSX } from "solid-js";
import { listText } from "../../state/catalog";
import type { SharedFacts } from "../../state/preparedForm";
import {
  FILTERS, PAPOTE_VARIABLES, blockEntries, inputSnippet, insertFilter, insertSnippet, validEnvName, variableSnippet, type Inserted, type Snippet,
} from "../../state/preparedInsert";
import type { InputForm } from "../../state/preparedInputs";
import { pst } from "../../state/preparedSettingsStrings";
import { Button, Chip, Menu, MenuGroup, MenuHeading, MenuItem, Popover, TextField } from "../lib";
import { PC_ENV_ASK, PC_ERR, PC_NOTE, PC_PH_BAR } from "./preparedLook";

type Kind = "fact" | "papote" | "env" | "input" | "block" | "filter";
const ICONS: Record<Kind, string> = { fact: "layers", papote: "code", env: "monitor", input: "type", block: "git-branch", filter: "funnel" };
const KINDS: readonly Kind[] = ["fact", "papote", "env", "input", "block", "filter"];

export function PreparedInsert(props: {
  /** The template's text area, whose selection the insertion replaces or wraps. */
  area: () => HTMLTextAreaElement | undefined;
  value: string;
  shared: SharedFacts;
  inputs: readonly InputForm[];
  /** Whether it may name `env.*`: the person's own presets only. */
  envAllowed: boolean;
  /** The env names the checked template uses, offered again. */
  envUsed: readonly string[];
  disabled: boolean;
  onInput: (value: string) => void;
}) {
  const [open, setOpen] = createSignal<Kind | null>(null);
  const anchors: Partial<Record<Kind, HTMLElement>> = {};
  const close = () => { setOpen(null); };

  /** Applies an insertion at the area's selection, then puts the focus back there with the range to select. */
  const apply = (make: (value: string, start: number, end: number) => Inserted) => {
    const el = props.area();
    const start = el?.selectionStart ?? props.value.length;
    const end = el?.selectionEnd ?? start;
    const done = make(props.value, start, end);
    props.onInput(done.text);
    if (!el) return;
    const select = () => {
      el.focus();
      el.setSelectionRange(done.start, done.end);
    };
    // Now, so the menu closing finds the focus outside it and leaves it; again once the value is drawn.
    select();
    queueMicrotask(select);
  };
  const put = (snippet: Snippet) => { apply((v, s, e) => insertSnippet(v, s, e, snippet)); };
  const item = (label: string, snippet: Snippet, detail?: string): JSX.Element => (
    <MenuItem label={label} detail={detail} class="font-mono" data-insert={label} onSelect={() => { put(snippet); }} />
  );
  const placesOf = (p: SharedFacts["partial"][number]) => listText(p.places.map((o) => o.label));

  return (
    <>
      <fieldset class={`m-0 min-inline-0 border-0 ${PC_PH_BAR}`} aria-label={pst("insert.label")} data-part="insert">
        <span aria-hidden="true">{pst("insert.label")}</span>
        <For each={KINDS}>
          {(kind) => (
            <Chip
              ref={(el: HTMLElement) => { anchors[kind] = el; }}
              icon={ICONS[kind]}
              caret
              label={pst(`insert.${kind}` as const)}
              title={kind === "env" && !props.envAllowed ? pst("insert.env.plugin") : undefined}
              disabled={props.disabled || (kind === "env" && !props.envAllowed)}
              data-insert-menu={kind}
              onPress={() => { setOpen(kind); }}
            />
          )}
        </For>
      </fieldset>

      <Menu open={open() === "fact"} anchor={anchors.fact} label={pst("insert.fact")} onClose={close} data-menu="insert-fact">
        <MenuGroup label={pst("insert.fact.common")}>
          <For each={props.shared.common}>{(f) => item(`{{ fact.${f} }}`, variableSnippet(`fact.${f}`))}</For>
        </MenuGroup>
        <Show when={props.shared.partial.length > 0}>
          <MenuGroup label={pst("insert.fact.partial")}>
            <For each={props.shared.partial}>{(p) => item(`{{ fact.${p.fact} }}`, variableSnippet(`fact.${p.fact}`), pst("insert.fact.at", { places: placesOf(p) }))}</For>
          </MenuGroup>
        </Show>
        <Show when={props.shared.unknown.length > 0}>
          <MenuHeading label={pst("insert.fact.unknown", { places: listText(props.shared.unknown.map((o) => o.label)) })} />
        </Show>
      </Menu>

      <Menu open={open() === "papote"} anchor={anchors.papote} label={pst("insert.papote")} onClose={close} data-menu="insert-papote">
        <For each={PAPOTE_VARIABLES}>{(v) => item(`{{ papote.${v.name} }}`, variableSnippet(`papote.${v.name}`), pst(v.key))}</For>
        <MenuHeading label={pst("insert.papote.undefined")} />
      </Menu>

      <Menu open={open() === "input"} anchor={anchors.input} label={pst("insert.input")} onClose={close} data-menu="insert-input">
        <Show when={props.inputs.length > 0} fallback={<MenuHeading label={pst("insert.input.none")} />}>
          <For each={props.inputs}>
            {(i) => item(`input.${i.name}`, inputSnippet(i.name, i.type), i.label.trim() === "" ? pst(`input.type.${i.type}` as const) : i.label)}
          </For>
        </Show>
      </Menu>

      <Menu open={open() === "block"} anchor={anchors.block} label={pst("insert.block")} onClose={close} data-menu="insert-block">
        <For each={blockEntries()}>{(b) => item(b.label, b.snippet)}</For>
        <MenuHeading label={pst("insert.block.trim")} />
      </Menu>

      <Menu open={open() === "filter"} anchor={anchors.filter} label={pst("insert.filter")} onClose={close} data-menu="insert-filter">
        <MenuGroup label={pst("insert.filter.head")}>
          <For each={FILTERS}>
            {(f) => <MenuItem label={`| ${f}`} class="font-mono" data-insert={`| ${f}`} onSelect={() => { apply((v, s, e) => insertFilter(v, s, e, f)); }} />}
          </For>
        </MenuGroup>
      </Menu>

      <Popover open={open() === "env"} anchor={anchors.env} label={pst("insert.env")} width={20} onClose={close} data-popover="insert-env">
        <EnvAsk used={props.envUsed} onInsert={(name) => { put(variableSnippet(`env.${name}`)); close(); }} />
      </Popover>
    </>
  );
}

/** The env variable's name, asked before it goes in; the names the template uses already, offered. */
function EnvAsk(props: { used: readonly string[]; onInsert: (name: string) => void }) {
  const [name, setName] = createSignal("");
  const [tried, setTried] = createSignal(false);
  const bad = () => tried() && !validEnvName(name().trim());
  const submit = () => {
    setTried(true);
    const n = name().trim();
    if (validEnvName(n)) props.onInsert(n);
  };
  return (
    <div class={PC_ENV_ASK}>
      <TextField
        label={pst("insert.env.name")}
        value={name()}
        placeholder="GITHUB_USER"
        autoFocus
        aria-invalid={bad()}
        data-field="env-name"
        onInput={(v) => { setName(v); }}
        onSubmit={submit}
      />
      <Show when={bad()}><p class={PC_ERR} role="alert">{pst("insert.env.invalid")}</p></Show>
      <p class={PC_NOTE}>{pst("insert.env.note")}</p>
      <Show when={props.used.length > 0}>
        <span class={PC_NOTE}>{pst("insert.env.used")}</span>
        <div class="flex flex-wrap gap-1">
          <For each={props.used}>{(n) => <Chip mono label={n} data-env-used={n} onPress={() => { props.onInsert(n); }} />}</For>
        </div>
      </Show>
      <Button tone="primary" data-action="insert-env" onPress={submit}>{pst("insert.env.do")}</Button>
    </div>
  );
}
