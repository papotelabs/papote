// A bell entry's button, in the bell and in its toast (mockup generic/notifications.html): needs
// you → Answer (opens the conversation) while its card waits, Open conversation once it settled, a notify → its own button (the card's path, notifyRun.ts)
// or Open conversation without one, a finished turn → Open conversation, a notice → See Activity,
// or Unlock… (`secretStoreLocked`) / Detect again (`programMissing`), read from the saved entry.
// Opening (openEntry) removes the entry from the bell and takes its toast away; a button that does
// something else (a notify's own, Undo, Detect again) marks it read. `onDone` lets the bell close. In the bell
// (`opens={false}`) Answer and Open conversation are left out: the row itself opens it. A notice
// (an error the refusal desk raised) also offers Investigate (state/investigate.ts).

import type { NotificationParams } from "@bindings/NotificationParams";
import type { MissingProgram } from "@bindings/MissingProgram";
import type { PluginAutoUpdatedParams } from "@bindings/PluginAutoUpdatedParams";
import { undoLast } from "../../state/installFlow";
import { Match, Show, Switch, createSignal } from "solid-js";
import { activityHref, entryHref, pluginNameIn } from "../../state/bellLinks";
import { pluginGrantsHref } from "../../state/pluginPage";
import { answerCard, messageOf, workspaces } from "../../state/client";
import { pl } from "../../state/pluginLifeStrings";
import { detectPrograms } from "../../state/programs";
import { secx } from "../../state/secretStrings";
import { askUnlock } from "../../state/unlockPrompt";
import { dl } from "../../state/devLoopStrings";
import { nt } from "../../state/notificationStrings";
import { bell, openEntry } from "../../state/notifications";
import { toasts } from "../../state/toasts";
import { DevRestartNote } from "../cards/DevRestartNote";
import { followNotify, useNotifyRun } from "../cards/notifyRun";
import { Button } from "../lib";
import { InvestigateButton } from "../InvestigateButton";
import { conversationRef, type ErrorContext } from "../../state/investigate";

/** Presses already recorded this session, so a second press records nothing (the server would ignore it). */
const recorded = new Set<string>();

/** What Investigate tells of a notice (an error the refusal desk raised): its words, plugin and facts. */
export function noticeContext(n: NotificationParams, surface: "bell" | "toast"): ErrorContext {
  const details: Record<string, string> = {};
  if (n.workspace !== undefined) details["Workspace"] = n.workspace;
  if (n.refused !== undefined) {
    details["Refused"] = `${n.refused.resource} ${n.refused.target}${n.refused.access === undefined ? "" : ` (${n.refused.access})`}`;
  }
  if (n.programMissing !== undefined) details["Missing program"] = `${n.programMissing.program}: ${n.programMissing.reason}`;
  if (n.secretStoreLocked === true) details["Secret store"] = "locked";
  const plugin = n.refused?.plugin ?? n.programMissing?.plugin;
  return {
    surface,
    message: n.body === undefined ? n.title : `${n.title}\n${n.body}`,
    ...(n.conversation === undefined ? {} : { conversation: conversationRef(n.conversation) }),
    ...(plugin === undefined ? {} : { plugin }),
    code: n.kind,
    details,
    at: n.at,
  };
}

export function EntryActions(props: { entry: NotificationParams; class: string; onDone?: () => void; opens?: boolean }) {
  // In the bell its row is not opened from here (`opens={false}`); its toast's is.
  const surface = () => (props.opens === false ? "bell" : "toast");
  return (
    <>
      <EntryButtons {...props} />
      {/* Not on a refusal: a permission not granted is no failure to look into, and its entry says where to allow it. */}
      <Show when={props.entry.kind === "notice" && props.entry.refused === undefined}>
        <InvestigateButton class={props.class} context={() => noticeContext(props.entry, surface())} />
      </Show>
    </>
  );
}

function EntryButtons(props: { entry: NotificationParams; class: string; onDone?: () => void; opens?: boolean }) {
  const open = (href: string | null) => {
    openEntry(props.entry, href);
    props.onDone?.();
  };
  const conversationHref = () => (props.opens === false || props.entry.conversation === undefined ? null : entryHref(props.entry));
  return (
    <Switch>
      <Match when={props.entry.kind === "needs-you" && props.entry.settled === undefined && conversationHref()}>
        {(href) => (
          <div class={props.class}>
            <Button tone="primary" data-action="entry-answer" onPress={() => { open(href()); }}>
              {nt("act.answer")}
            </Button>
          </div>
        )}
      </Match>
      <Match when={props.entry.kind === "notify" && props.entry.action}>
        <NotifyActionButton entry={props.entry} class={props.class} onDone={props.onDone} />
      </Match>
      <Match when={props.entry.kind === "plugin-updated" && props.entry.pluginUpdated}>
        {(updated) => <UndoActions entry={props.entry} updated={updated()} class={props.class} onDone={props.onDone} />}
      </Match>
      <Match when={props.entry.kind !== "notice" && props.entry.kind !== "plugin-updated" && conversationHref()}>
        {(href) => (
          <div class={props.class}>
            <Button data-action="entry-open" onPress={() => { open(href()); }}>{nt("act.open")}</Button>
          </div>
        )}
      </Match>
      <Match when={props.entry.kind === "notice" && props.entry.secretStoreLocked === true}>
        <UnlockActions entry={props.entry} class={props.class} onDone={props.onDone} />
      </Match>
      <Match when={props.entry.kind === "notice" && props.entry.programMissing}>
        {(missing) => <DetectActions entry={props.entry} missing={missing()} class={props.class} onDone={props.onDone} />}
      </Match>
      <Match when={props.entry.kind === "notice" && props.entry.workspace}>
        {(ws) => (
          <div class={props.class}>
            {/* A refusal is allowed on the plugin's page in Settings, in that workspace: the way there. */}
            <Show when={props.entry.refused}>
              {(r) => (
                <Button tone="primary" data-action="entry-plugin-settings" onPress={() => { open(pluginGrantsHref(r().plugin, ws())); }}>
                  {nt("act.pluginSettings", { plugin: pluginNameIn(workspaces.list, r().plugin, ws()) })}
                </Button>
              )}
            </Show>
            <Button data-action="entry-activity" onPress={() => { open(activityHref(ws())); }}>{nt("act.activity")}</Button>
          </div>
        )}
      </Match>
    </Switch>
  );
}

/** A notify's own button, followed as its card's is; the press recorded once on its card. */
function NotifyActionButton(props: { entry: NotificationParams; class: string; onDone?: (() => void) }) {
  const action = useNotifyRun(() => props.entry.workspace ?? null, () => props.entry.action, () => props.entry.card ?? null);
  const command = () => {
    const t = action.target();
    return t?.kind === "command" ? t.command : null;
  };
  const isApp = () => action.target()?.kind === "app";
  const record = async () => {
    const card = props.entry.card;
    if (card === undefined || recorded.has(card)) return;
    recorded.add(card);
    // The card shows the press; a failure here changes nothing the person waits on.
    await answerCard(card, { kind: "notification" }).catch(() => { recorded.delete(card); });
  };
  const press = async () => {
    if (!(await followNotify(action, record))) return;
    void bell.markRead([props.entry.id]);
    toasts.dismissEntry(props.entry.id);
    props.onDone?.();
  };
  const title = () => {
    const why = action.why();
    if (why !== null) return why;
    if (isApp()) return dl("act.restartTitle");
    return command() === null ? undefined : nt("act.runs", { command: command() ?? "" });
  };
  return (
    <div class={props.class}>
      <Button
        tone={isApp() ? "primary" : undefined}
        disabled={action.why() !== null}
        title={title()}
        data-action="entry-notify"
        data-target={action.target()?.kind}
        onPress={() => void press()}
      >
        {action.target()?.label}
      </Button>
      <Show when={isApp() ? action.why() : null}>
        {(w) => <span class="text-xs text-muted" data-notify-why="">{w()}</span>}
      </Show>
      <Show when={isApp()}><DevRestartNote origin={props.entry.card ?? null} error={false} /></Show>
      <Show when={command()}>
        {(c) => <span class="text-xs text-muted">{nt("act.runsShort", { command: c() })}</span>}
      </Show>
    </div>
  );
}

/** A self-applied update's Undo: `plugin.undoInstall`, answered by the same toasts as the manual Undo. */
function UndoActions(props: { entry: NotificationParams; updated: PluginAutoUpdatedParams; class: string; onDone?: (() => void) }) {
  const undo = () => {
    void bell.markRead([props.entry.id]);
    toasts.dismissEntry(props.entry.id);
    void undoLast(props.updated.plugin, props.updated.name);
    props.onDone?.();
  };
  return (
    <div class={props.class}>
      <Button icon="undo-2" data-action="entry-undo" onPress={undo}>{nt("act.undo")}</Button>
    </div>
  );
}

/** A locked store's notice: Unlock… opens the prompt; Later puts the toast away. */
function UnlockActions(props: { entry: NotificationParams; class: string; onDone?: (() => void) }) {
  const later = () => {
    toasts.dismissEntry(props.entry.id);
    props.onDone?.();
  };
  const unlock = () => {
    const ws = props.entry.workspace;
    const name = ws === undefined ? undefined : workspaces.list.find((w) => w.slug === ws)?.name ?? ws;
    askUnlock(name === undefined ? {} : { workspace: name });
    later();
  };
  return (
    <div class={props.class}>
      <Button tone="primary" data-action="entry-unlock" onPress={unlock}>{secx("store.unlock")}</Button>
      <Button data-action="entry-later" onPress={later}>{secx("toast.later")}</Button>
    </div>
  );
}

/** A missing program's notice: Detect again runs `plugin.detectPrograms` for its plugin there. */
function DetectActions(props: { entry: NotificationParams; missing: MissingProgram; class: string; onDone?: (() => void) }) {
  const [busy, setBusy] = createSignal(false);
  const [said, setSaid] = createSignal<string | null>(null);
  const later = () => {
    toasts.dismissEntry(props.entry.id);
    props.onDone?.();
  };
  const detect = async () => {
    const ws = props.entry.workspace;
    if (ws === undefined || busy()) return;
    setBusy(true);
    setSaid(null);
    try {
      await detectPrograms(ws, props.missing.plugin);
      void bell.markRead([props.entry.id]);
      later();
    } catch (err) {
      setSaid(pl("prog.detectFailed", { message: messageOf(err) }));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class={props.class}>
      <Button tone="primary" icon="refresh-cw" disabled={busy()} data-action="entry-detect" onPress={() => void detect()}>
        {busy() ? pl("prog.detecting") : pl("prog.detect")}
      </Button>
      <Button data-action="entry-later" onPress={later}>{pl("toast.later")}</Button>
      <Show when={said()}>{(m) => <span class="text-xs text-bad-text" role="alert">{m()}</span>}</Show>
    </div>
  );
}
