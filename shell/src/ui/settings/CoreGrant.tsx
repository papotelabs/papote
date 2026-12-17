// Settings › This workspace › Permissions: Papote's own permissions (wiki: Permissions and approval
// levels › 8; Core tools and cards › Which programs: the grant). It replaces Commands. The programs
// the Assistant's command tool (`papote.run_trimmed`) may run here and the hosts its commands may
// reach, as the two lists every owner has: **Granted** (each item with its size, each program with
// where it runs from, **Block** and **Remove**) and **Blocked** (**Unblock**); new ones are added by
// name below. Read with `settings.corePermissions` when the card is shown and when the window comes
// back into view (Always allow on a refusal card writes it without telling anyone); changed with
// `settings.changeCoreGrant`, after which the lists are read again. `-32002`: this Papote has no
// sandbox, so no commands.
//
// No mockup draws this card: it takes the Folder card's frame and the plugin page's lists.

import type { CoreGrantChange } from "@bindings/CoreGrantChange";
import type { PermissionsView } from "@bindings/PermissionsView";
import type { Workspace } from "@bindings/Workspace";
import { Match, Show, Switch, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection, messageOf } from "../../state/client";
import { coreChangeOf, grantErrorText, networkEntry, programEntry, unavailable, COMMANDS_UNAVAILABLE, type Entry } from "../../state/coreGrant";
import { PAPOTE_ANYTHING_ELSE } from "../../state/permissionWords";
import { Loader } from "../brand/Loader";
import { CARD, GRANT_ADD, NOTE_LINE } from "./look";
import { PermissionLists } from "./PermissionLists";
import { Button, Glyph, TextField } from "../lib";
import { ps, psAround } from "./permissionStrings";

type Load = { status: "loading" } | { status: "ready"; view: PermissionsView } | { status: "unavailable" } | { status: "error"; message: string };

/** The address fragment a permission-refused card of the core links here with. */
const ANCHOR = "#core-grant";

export function CoreGrant(props: { workspace: Workspace }) {
  const [load, setLoad] = createSignal<Load>({ status: "loading" });
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  let asked = 0;

  const read = (quiet = false) => {
    const mine = ++asked;
    const slug = props.workspace.slug;
    if (!quiet) setLoad({ status: "loading" });
    connection.request("settings.corePermissions", { workspace: slug }).then(
      (view) => { if (mine === asked) setLoad({ status: "ready", view }); },
      (err: unknown) => {
        if (mine !== asked) return;
        setLoad(unavailable(err) ? { status: "unavailable" } : { status: "error", message: messageOf(err) });
      },
    );
  };

  /** Sends one change, then reads the lists again. Answers whether it was saved. */
  const change = async (c: CoreGrantChange): Promise<boolean> => {
    if (busy()) return false;
    setBusy(true);
    setError(null);
    try {
      await connection.request("settings.changeCoreGrant", { workspace: props.workspace.slug, change: c });
      read(true);
      return true;
    } catch (err) {
      if (unavailable(err)) setLoad({ status: "unavailable" });
      else setError(grantErrorText(err, messageOf));
      return false;
    } finally {
      setBusy(false);
    }
  };

  // Read when shown, again for another workspace, and when the window comes back into view.
  createEffect(on(() => props.workspace.slug, () => { setError(null); read(); }));
  const onVisible = () => { if (document.visibilityState === "visible") read(true); };
  onMount(() => { document.addEventListener("visibilitychange", onVisible); });
  // Reached from a refusal card's link: brought into view once its content is there.
  let scrolled = window.location.hash !== ANCHOR;
  createEffect(() => {
    if (scrolled || load().status === "loading") return;
    scrolled = true;
    requestAnimationFrame(() => document.getElementById("core-grant")?.scrollIntoView({ block: "start" }));
  });
  onCleanup(() => { document.removeEventListener("visibilitychange", onVisible); asked += 1; });

  const view = () => {
    const l = load();
    return l.status === "ready" ? l.view : null;
  };
  const failed = () => {
    const l = load();
    return l.status === "error" ? l.message : null;
  };
  const granted = (kind: "program" | "network") => (view()?.granted ?? []).filter((r) => r.item.startsWith(`${kind}:`)).map((r) => r.item.slice(kind.length + 1));

  /** The intro around its two elements: the tool's name, then **Always allow**. */
  const intro = (): [string, string, string] => {
    const [before, rest] = psAround("core.intro", "tool", { workspace: props.workspace.name });
    const [middle = "", after = ""] = rest.split("{always}");
    return [before, middle, after];
  };
  return (
    <section class={CARD} id="core-grant" aria-labelledby="core-grant-h" aria-busy={load().status === "loading" || busy()}>
      <div>
        <h2 id="core-grant-h">{ps("core.title")}</h2>
        <p class="text-xs text-muted">
          {intro()[0]}<span class="font-mono">papote.run_trimmed</span>{intro()[1]}<b>{ps("core.always")}</b>{intro()[2]}
        </p>
      </div>
      <Switch>
        <Match when={load().status === "loading"}>
          <output class="flex items-center gap-2 text-xs text-muted"><Loader size={16} decorative /> {ps("core.loading")}</output>
        </Match>
        <Match when={load().status === "unavailable"}>
          <output class="block text-xs text-muted" data-core-grant="unavailable">{COMMANDS_UNAVAILABLE}</output>
        </Match>
        <Match when={failed()}>
          {(m) => (
            <div class="flex flex-wrap items-center gap-2">
              <p class="m-0 text-xs text-bad-text" role="alert">{ps("core.readFailed", { message: m() })}</p>
              <InvestigateError surface="settings" area="Papote's own permissions" message={ps("core.readFailed", { message: m() })} />
              <Button data-action="core-grant-retry" onPress={() => { read(); }}>{ps("core.retry")}</Button>
            </div>
          )}
        </Match>
        <Match when={view()}>
          {(v) => (
            <>
              <PermissionLists
                core
                view={v()}
                busy={busy()}
                none={ps("core.none")}
                onChange={(c) => { void change(coreChangeOf(c)); }}
              />
              <div class="flex flex-col gap-2" data-core-grant="add">
                <AddEntry
                  id="core-add-program"
                  label={ps("core.program")}
                  placeholder="cargo"
                  busy={busy()}
                  check={(text) => programEntry(text, granted("program"))}
                  onAdd={(name) => change({ addPrograms: [name] })}
                />
                <AddEntry
                  id="core-add-host"
                  label={ps("core.host")}
                  placeholder="https://crates.io"
                  busy={busy()}
                  check={(text) => networkEntry(text, granted("network"))}
                  onAdd={(entry) => change({ addNetwork: [entry] })}
                />
                <p class="m-0 text-xs text-muted">
                  {ps("core.proxy")}
                </p>
              </div>
              <p class="m-0 text-xs text-muted" data-part="anything-else">{PAPOTE_ANYTHING_ELSE}</p>
            </>
          )}
        </Match>
      </Switch>
      <Show when={error()}>{(m) => <><p class="text-xs text-bad-text" role="alert" data-core-grant-error="">{m()}</p><InvestigateError surface="settings" area="Papote's own permissions" message={m()} /></>}</Show>
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>{ps("core.kept", { workspace: props.workspace.name })}</span>
      </div>
    </section>
  );
}

function AddEntry(props: {
  id: string;
  label: string;
  placeholder: string;
  busy: boolean;
  check: (text: string) => Entry;
  onAdd: (value: string) => Promise<boolean>;
}) {
  const [text, setText] = createSignal("");
  const [error, setError] = createSignal<string | null>(null);
  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    const entry = props.check(text());
    if (!entry.ok) { setError(entry.error); return; }
    setError(null);
    if (await props.onAdd(entry.value)) setText("");
  };
  return (
    <form class={GRANT_ADD} novalidate onSubmit={(e) => void submit(e)}>
      <TextField
        id={props.id}
        class="font-mono"
        aria-label={props.label}
        placeholder={props.placeholder}
        spellcheck={false}
        autocomplete="off"
        aria-invalid={error() ? "true" : undefined}
        aria-describedby={error() ? `${props.id}-error` : undefined}
        value={text()}
        onInput={(v) => { setText(v); setError(null); }}
      />
      <Button type="submit" icon="plus" disabled={props.busy} data-action={`${props.id}-submit`}>{ps("core.add")}</Button>
      <Show when={error()}>{(m) => <p class="m-0 basis-full text-xs text-bad-text" id={`${props.id}-error`}>{m()}</p>}</Show>
    </form>
  );
}
