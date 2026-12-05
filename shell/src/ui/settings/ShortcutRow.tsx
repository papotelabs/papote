// One command of Settings › Keyboard shortcuts (mockup: files/keyboard-shortcuts.html): its title
// and id, its keys in a cell that records new ones when pressed, what it shares with another
// command of its scope, and Reset. Recording: the next key pressed is the new binding; Esc
// cancels, Backspace leaves it without a key, a reserved key is refused with the reason, a key
// another command of the scope has asks Replace / Cancel. The page holds who is recording.

import type { KeyBinding } from "@bindings/KeyBinding";
import { For, Match, Show, Switch, createSignal } from "solid-js";
import { pressBinding } from "../../keys/chord";
import { bindChange, type KeyCommandDef } from "../../keys/keymap";
import { keepChange, recordKey, type Recorded, type ShortcutRow as Row } from "../../keys/shortcutRows";
import { keyLabel, onMac } from "../../plugins/keys";
import { keys, overrides, resetBindings, setBindings } from "../../state/keymap";
import { messageOf } from "../../state/client";
import { Badge, Button } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { shortcutEntries } from "./settingsMenus";

/** English for now, in one place (wiki: UI component guidelines, "Until the layer exists"). */
export const ROW_T = {
  cell: (title: string, keysText: string, yours: boolean) => `Keys of ${title}: ${keysText}${yours ? ", set by you" : ""}. Press to change`,
  none: "no key",
  recording: "Press the new keys… · Esc cancels · Backspace leaves it empty",
  recordingName: (title: string) => `Recording the keys of ${title}`,
  reserved: "Reserved by Papote",
  reservedNote: "reserved",
  refused: (key: string) => `${key} is reserved by Papote: it opens the palette, Settings or closes what is open, everywhere. Choose another key.`,
  tryAgain: "Try again",
  taken: (key: string, who: string, scope: string) => `${key} is ${who}, scope ${scope}. Replace: it loses the key.`,
  replace: "Replace",
  cancel: "Cancel",
  also: (who: string) => `also ${who}`,
  wins: (who: string) => `${who} has it`,
  keep: "Keep it here",
  yours: (defaults: string) => `yours · default: ${defaults}`,
  reset: "Reset",
  global: "System-wide",
  globalNote: "In the desktop app, these keys also work while Papote is not in front.",
} as const;

const who = (d: KeyCommandDef) => `${d.ownerName} · ${d.title}`;

export function ShortcutRow(props: {
  row: Row;
  defs: readonly KeyCommandDef[];
  recording: boolean;
  onRecord: (on: boolean) => void;
}) {
  const mac = onMac();
  const label = (k: string) => keyLabel(k, mac);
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

  const defaults = () => (props.row.def.defaults.length > 0 ? props.row.def.defaults.map(label).join(", ") : ROW_T.none);
  const keysText = () => (props.row.keys.length > 0 ? props.row.keys.map(label).join(", ") : ROW_T.none);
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
      <th scope="row">
        {props.row.def.title}
        <Show when={props.row.def.global}>
          {" "}
          <Badge class="ms-1 align-middle" title={ROW_T.globalNote}>{ROW_T.global}</Badge>
        </Show>
        <span class="cid">{props.row.key}</span>
      </th>
      <td>
        <Switch>
          <Match when={props.row.def.locked}>
            <span class="keycell locked" title={ROW_T.reserved}>
              <For each={props.row.keys}>{(k) => <kbd class="kbd">{label(k)}</kbd>}</For>
              <i class="ico ico-lock" aria-hidden="true" />
              <span class="sr-only">{ROW_T.reserved}</span>
            </span>
          </Match>
          <Match when={props.recording}>
            <Button
              ref={(el: HTMLButtonElement) => { queueMicrotask(() => { el.focus(); }); }}
              class="keycell rec"
              data-key-recorder=""
              aria-label={ROW_T.recordingName(props.row.def.title)}
              aria-describedby={`rec-${props.row.key}`}
              onKeyDown={onRecorderKey}
              onBlur={() => { stop(false); }}
              onPress={() => { stop(true); }}
            >
              <output id={`rec-${props.row.key}`}>{ROW_T.recording}</output>
            </Button>
          </Match>
          <Match when={true}>
            <Button
              ref={(el: HTMLButtonElement) => { cell = el; }}
              class={props.row.yours ? "keycell set-by-you" : "keycell"}
              data-keycell={props.row.key}
              aria-label={ROW_T.cell(props.row.def.title, keysText(), props.row.yours)}
              disabled={busy()}
              onPress={record}
            >
              <For each={props.row.keys} fallback={<span class="none">{ROW_T.none}</span>}>
                {(k) => <kbd class="kbd">{label(k)}</kbd>}
              </For>
            </Button>
          </Match>
        </Switch>
        <Show when={props.row.yours}>
          {" "}<span class="overridden">{ROW_T.yours(defaults())}</span>
        </Show>
        <For each={props.row.conflicts}>
          {(c) => (
            <span class="ks-clash-line">
              <span class="clash" data-clash={c.key}>
                ⚠ {ROW_T.also(c.others.map(who).join(", "))}
                <Show when={c.winner !== props.row.def}> · <i>{ROW_T.wins(c.winner.ownerName)}</i></Show>
              </span>
              <Button emphasis="low" data-action="keep-key" onPress={() => { void apply(keepChange(props.defs, overrides(), props.row.def, c.key, mac)); }}>
                {ROW_T.keep}
              </Button>
            </span>
          )}
        </For>
        <Show when={asked()}>
          {(a) => (
            <div class="resolve" classList={{ refused: a().kind === "reserved" }} role="alert" data-ask={a().kind}>
              <Show
                when={a().kind === "taken" ? a() as Extract<Recorded, { kind: "taken" }> : null}
                fallback={
                  <>
                    <i class="ico ico-lock" aria-hidden="true" />
                    <span>{ROW_T.refused(label((a() as Extract<Recorded, { kind: "reserved" }>).key))}</span>
                    <span class="spacer" />
                    <Button onPress={() => { setAsked(null); props.onRecord(true); }}>{ROW_T.tryAgain}</Button>
                  </>
                }
              >
                {(t) => (
                  <>
                    <span>{ROW_T.taken(label(t().key), t().holders.map(who).join(", "), props.row.def.scope)}</span>
                    <span class="spacer" />
                    <Button onPress={() => { setAsked(null); cell?.focus(); }}>{ROW_T.cancel}</Button>
                    <Button tone="primary" data-action="replace" disabled={busy()} onPress={() => { void bind(t().key); }}>{ROW_T.replace}</Button>
                  </>
                )}
              </Show>
            </div>
          )}
        </Show>
        <Show when={error()}>{(m) => <p class="form-error" role="alert">{m()}</p>}</Show>
      </td>
      <td class="scope">{props.row.def.scope}</td>
      <td>
        <Show when={props.row.def.locked} fallback={
          <Show when={props.row.yours}>
            <Button
              emphasis="low"
              data-action="reset-command"
              disabled={busy()}
              onPress={resetOne}
            >
              {ROW_T.reset}
            </Button>
          </Show>
        }>
          <span class="xs muted">{ROW_T.reservedNote}</span>
        </Show>
      </td>
    </tr>
  );
}
