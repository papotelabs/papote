// One command of Settings › Keyboard shortcuts (mockup: files/keyboard-shortcuts.html): its title
// and id, its keys in a cell that records new ones when pressed, what it shares with another
// command of its scope, and Reset. Recording: the next key pressed is the new binding; Esc
// cancels, Backspace leaves it without a key, a reserved key is refused with the reason, a key
// another command of the scope has asks Replace / Cancel. The page holds who is recording.

import type { KeyBinding } from "@bindings/KeyBinding";
import { For, Match, Show, Switch, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { pressBinding } from "../../keys/chord";
import { bindChange, type KeyCommandDef } from "../../keys/keymap";
import { scopeName } from "../../keys/scopeWords";
import { keepChange, recordKey, type Recorded, type ShortcutRow as Row } from "../../keys/shortcutRows";
import { keyLabel, onMac } from "../../plugins/keys";
import { keys, overrides, resetBindings, setBindings } from "../../state/keymap";
import { messageOf } from "../../state/client";
import { Badge, Button, Glyph } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { shortcutEntries } from "./settingsMenus";
import { catalogue } from "../../state/catalog";

/** The row's words, as the other `*Strings.ts` (wiki: UI component guidelines › 1): values put in by name (state/catalog.ts). */
const EN = {
  cell: "Keys of {title}: {keys}. Press to change",
  cellYours: "Keys of {title}: {keys}, set by you. Press to change",
  none: "no key",
  recording: "Press the new keys…",
  recordingHint: "Esc cancels · Backspace leaves it empty",
  recordingName: "Recording the keys of {title}",
  reserved: "Reserved by Papote",
  reservedNote: "reserved",
  refused: "{key} is reserved by Papote: it opens the palette, Settings or closes what is open, everywhere. Choose another key.",
  tryAgain: "Try again",
  taken: "{key} is {who}, scope {scope}. Replace: it loses the key.",
  replace: "Replace",
  cancel: "Cancel",
  also: "also {who}",
  wins: "{who} has it",
  keep: "Keep it here",
  yours: "yours · default: {defaults}",
  reset: "Reset",
  global: "System-wide",
  globalNote: "In the desktop app, these keys also work while Papote is not in front.",
  who: "{owner} · {title}",
} as const;

const kt = catalogue(EN).t;

const who = (d: KeyCommandDef) => kt("who", { owner: d.ownerName, title: d.title });

export function ShortcutRow(props: {
  row: Row;
  defs: readonly KeyCommandDef[];
  recording: boolean;
  onRecord: (on: boolean) => void;
}) {
  const mac = onMac();
  const label = (k: string) => keyLabel(k, mac);
  const scope = (s: string) => scopeName(s, props.defs);
  const hintId = () => `rec-${props.row.key}`;
  const [asked, setAsked] = createSignal<Recorded | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  let cell: HTMLButtonElement | undefined;

  const send = async (work: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
      setAsked(null);
    } catch (e) {
      setError(messageOf(e));
    } finally {
      setBusy(false);
    }
  };
  const apply = (change: KeyBinding[]) => send(() => setBindings(change));
  const resetOne = () => {
    const params = { commands: [{ owner: props.row.def.owner, command: props.row.def.id }] };
    void send(() => resetBindings(params));
  };
  const bind = (key: string | null) => apply(bindChange(props.defs, overrides(), props.row.def, key, mac));

  const stop = (focusCell: boolean) => {
    props.onRecord(false);
    if (focusCell) queueMicrotask(() => cell?.focus());
  };
  const onRecorderKey = (e: KeyboardEvent) => {
    if (e.isComposing || e.repeat) return;
    if (e.key === "Tab") {
      stop(false);
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    const r = recordKey(props.defs, overrides(), props.row.def, pressBinding(e, mac), keys.reserved, mac);
    if (r === null) return;
    stop(true);
    switch (r.kind) {
      case "cancel":
      case "same":
        return;
      case "clear":
        void bind(null);
        return;
      case "free":
        void bind(r.key);
        return;
      default:
        setAsked(r);
    }
  };

  const defaults = () => (props.row.def.defaults.length > 0 ? props.row.def.defaults.map(label).join(", ") : kt("none"));
  const keysText = () => (props.row.keys.length > 0 ? props.row.keys.map(label).join(", ") : kt("none"));
  const record = () => {
    setAsked(null);
    setError(null);
    props.onRecord(true);
  };
  /** Change… (as a press on the keys), Reset when yours | Copy command id. */
  const menu = () => shortcutEntries(
    { id: props.row.key, locked: props.row.def.locked, yours: props.row.yours, busy: busy() },
    { change: record, reset: resetOne },
  );

  return (
    <tr classList={{ conflict: props.row.conflicts.length > 0 }} data-command={props.row.key} ref={(el) => { contextMenu(el, menu); }}>
      {/* The command id is searched and copied (the row's menu), shown only in the tooltip. */}
      <th scope="row" title={props.row.key}>
        {props.row.def.title}
        <Show when={props.row.def.global}>
          {" "}
          <Badge class="ms-1 align-middle" title={kt("globalNote")}>{kt("global")}</Badge>
        </Show>
      </th>
      <td>
        <Switch>
          <Match when={props.row.def.locked}>
            <span class="keycell locked" title={kt("reserved")}>
              <For each={props.row.keys}>{(k) => <kbd class="kbd">{label(k)}</kbd>}</For>
              <i class="ico ico-lock" aria-hidden="true" />
              <span class="sr-only">{kt("reserved")}</span>
            </span>
          </Match>
          <Match when={props.recording}>
            <Button
              ref={(el: HTMLButtonElement) => { queueMicrotask(() => { el.focus(); }); }}
              class="keycell rec"
              data-key-recorder=""
              aria-label={kt("recordingName", { title: props.row.def.title })}
              aria-describedby={hintId()}
              onKeyDown={onRecorderKey}
              onBlur={() => { stop(false); }}
              onPress={() => { stop(true); }}
            >
              {kt("recording")}
            </Button>
            <span class="ks-rec-hint" id={hintId()}>{kt("recordingHint")}</span>
          </Match>
          <Match when={true}>
            <Button
              ref={(el: HTMLButtonElement) => { cell = el; }}
              class={props.row.yours ? "keycell set-by-you" : "keycell"}
              data-keycell={props.row.key}
              aria-label={kt(props.row.yours ? "cellYours" : "cell", { title: props.row.def.title, keys: keysText() })}
              disabled={busy()}
              onPress={record}
            >
              <For each={props.row.keys} fallback={<span class="none">{kt("none")}</span>}>
                {(k) => <kbd class="kbd">{label(k)}</kbd>}
              </For>
            </Button>
          </Match>
        </Switch>
        <Show when={props.row.yours}>
          {" "}<span class="overridden">{kt("yours", { defaults: defaults() })}</span>
        </Show>
        <For each={props.row.conflicts}>
          {(c) => (
            <span class="ks-clash-line">
              <span class="clash" data-clash={c.key}>
                <Glyph name="triangle-alert" /> {kt("also", { who: c.others.map(who).join(", ") })}
                <Show when={c.winner !== props.row.def}> · <i>{kt("wins", { who: c.winner.ownerName })}</i></Show>
              </span>
              <Button emphasis="low" data-action="keep-key" onPress={() => { void apply(keepChange(props.defs, overrides(), props.row.def, c.key, mac)); }}>
                {kt("keep")}
              </Button>
            </span>
          )}
        </For>
        <Show when={asked()}>
          {(a) => (
            <div class="resolve" classList={{ refused: a().kind === "reserved" }} role="alert" data-ask={a().kind}>
              <Switch>
                <Match when={(() => { const v = a(); return v.kind === "taken" ? v : null; })()}>
                  {(t) => (
                    <>
                      <span>{kt("taken", { key: label(t().key), who: t().holders.map(who).join(", "), scope: scope(props.row.def.scope) })}</span>
                      <span class="spacer" />
                      <Button onPress={() => { setAsked(null); cell?.focus(); }}>{kt("cancel")}</Button>
                      <Button tone="primary" data-action="replace" disabled={busy()} onPress={() => { void bind(t().key); }}>{kt("replace")}</Button>
                    </>
                  )}
                </Match>
                <Match when={(() => { const v = a(); return v.kind === "reserved" ? v : null; })()}>
                  {(r) => (
                    <>
                      <i class="ico ico-lock" aria-hidden="true" />
                      <span>{kt("refused", { key: label(r().key) })}</span>
                      <span class="spacer" />
                      <Button onPress={() => { setAsked(null); props.onRecord(true); }}>{kt("tryAgain")}</Button>
                    </>
                  )}
                </Match>
              </Switch>
            </div>
          )}
        </Show>
        <Show when={error()}>{(m) => <><p class="form-error" role="alert">{m()}</p><InvestigateError surface="settings" area="Keyboard shortcuts: shortcut" message={m()} /></>}</Show>
      </td>
      <td class="scope" title={props.row.def.scope}>{scope(props.row.def.scope)}</td>
      <td>
        <Show when={props.row.def.locked} fallback={
          <Show when={props.row.yours}>
            <Button
              emphasis="low"
              data-action="reset-command"
              disabled={busy()}
              onPress={resetOne}
            >
              {kt("reset")}
            </Button>
          </Show>
        }>
          <span class="xs muted">{kt("reservedNote")}</span>
        </Show>
      </td>
    </tr>
  );
}
