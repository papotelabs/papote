// The parts a confirmation card draws only when a plugin asks (`source: "plugin"`, a plugin's own
// `confirm.ask` in the middle of its tool call): who asks, named as the plugin and never as Papote,
// what it acts on (`target`, prominent and monospace), its warnings as a list, and the
// type-to-confirm field (`typeToConfirm`) that keeps Confirm off until it holds the text exactly.
// Every text here is the plugin's own, made visible by the core; each is isolated from its neighbours.

import type { ConfirmationData } from "@bindings/ConfirmationData";
import { For, Show, createUniqueId } from "solid-js";
import { cvt, cvtAround } from "../../state/conversationStrings";
import { Glyph, TextField } from "../lib";
import type { MenuEntry } from "../lib/contextMenu";
import { CONFIRM_PLUGIN_HEAD, CONFIRM_TARGET, CONFIRM_WARNINGS, LINE_MUTED, TYPE_CONFIRM } from "./look";
import { cx } from "../lib/native";

/** The asking plugin's display name: its name, else its id, else "A plugin". */
export function pluginNameOf(data: ConfirmationData): string {
  const name = data.plugin?.name.trim() ?? "";
  if (name !== "") return name;
  const id = data.plugin?.id.trim() ?? "";
  return id === "" ? "A plugin" : id;
}

/** Whether a Confirm may be sent: always without `typeToConfirm`, else only once `typed` equals it exactly. */
export function typedMatches(want: string | undefined, typed: string): boolean {
  return want === undefined || want === "" || typed === want;
}

/** A mapper of the card's menu entries: Confirm off, with why, until the type-to-confirm field matches. */
export function untilTyped(ok: boolean): (e: MenuEntry) => MenuEntry {
  return (e) => (!ok && typeof e === "object" && e.id === "confirm" ? { ...e, disabled: true, detail: cvt("card.typeFirst") } : e);
}

/** "<plugin> asks", then that a plugin, not Papote, asks, during the agent's tool call. */
export function PluginAsks(props: { data: ConfirmationData; agent: string }) {
  const [before, after] = cvtAround("card.pluginAsks", "plugin");
  return (
    <p class={cx(CONFIRM_PLUGIN_HEAD, LINE_MUTED)} data-plugin-asks={props.data.plugin?.id ?? ""}>
      <Glyph name="puzzle" />
      <span>{before}<b>{pluginNameOf(props.data)}</b>{after}</span>
      <span>· {cvt("card.pluginNotPapote", { agent: props.agent })}</span>
    </p>
  );
}

/** The target, the warnings: what the plugin's action acts on and what it warns of. */
export function PluginFacts(props: { data: ConfirmationData }) {
  const warnings = () => (props.data.warnings ?? []).filter((w) => w.trim() !== "");
  return (
    <>
      <Show when={props.data.target?.trim()}>
        {(target) => (
          <p class={CONFIRM_TARGET} data-target="">
            <span class={LINE_MUTED}>{cvt("card.pluginTarget")}</span>
            <code>{target()}</code>
          </p>
        )}
      </Show>
      <Show when={warnings().length > 0}>
        <ul class={CONFIRM_WARNINGS} aria-label={cvt("card.pluginWarnings", { plugin: pluginNameOf(props.data) })} data-warnings="">
          <For each={warnings()}>
            {(w) => (
              <li>
                <Glyph name="triangle-alert" />
                <span>{w}</span>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </>
  );
}

/** "Type <text> to confirm" over its field; Enter confirms once it matches. */
export function TypeToConfirm(props: {
  want: string;
  value: string;
  disabled: boolean;
  onInput: (value: string) => void;
  onEnter: () => void;
}) {
  const id = createUniqueId();
  const [before, after] = cvtAround("card.typeToConfirm", "text");
  return (
    <div class={TYPE_CONFIRM} data-type-to-confirm="">
      <label for={id}>{before}<b>{props.want}</b>{after}</label>
      <TextField
        id={id}
        value={props.value}
        disabled={props.disabled}
        maxLength={1000}
        autocomplete="off"
        autocapitalize="off"
        spellcheck={false}
        data-field="typed"
        onInput={(v) => { props.onInput(v); }}
        onSubmit={() => { props.onEnter(); }}
      />
    </div>
  );
}
