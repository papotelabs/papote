// Settings › This workspace › Commands: the core's own grant (wiki: Core tools and cards › Which
// programs: the grant). The programs the Assistant's command tool (`papote.run_trimmed`) may run
// here, each with where it runs from and its large-permission class, and the hosts its commands
// may reach; each removable, and new ones added by name. Read with `settings.coreGrant` when the
// card is shown and when the window comes back into view (Always allow on a refusal card writes
// it without telling anyone); changed with `settings.changeCoreGrant`, whose answer is the grant
// as it now is. `-32002`: this Papote has no sandbox, so no commands.
//
// No mockup draws this card: it takes the Folder card's frame and the grant list's chips and labels.

import type { CoreGrantChange } from "@bindings/CoreGrantChange";
import type { CoreGrantView } from "@bindings/CoreGrantView";
import type { Workspace } from "@bindings/Workspace";
import { For, Match, Show, Switch, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";
import { connection, messageOf } from "../../state/client";
import { grantErrorText, networkEntry, programEntry, unavailable, COMMANDS_UNAVAILABLE, type Entry } from "../../state/coreGrant";
import { LARGE_WORDS, RUNS_AS_YOU } from "../../state/sandboxLines";
import { Loader } from "../brand/Loader";
import { PCHIP, PLABEL, PLABEL_BIG, PLABELS } from "../plugins/grantLook";
import { CARD, GRANT_ADD, GRANT_LIST, GRANT_ROW, GRANT_ROW_MAIN, NOTE_LINE } from "./look";
import { Button, Glyph, IconButton, TextField } from "../lib";

type Load = { status: "loading" } | { status: "ready"; grant: CoreGrantView } | { status: "unavailable" } | { status: "error"; message: string };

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
    connection.request("settings.coreGrant", { workspace: slug }).then(
      (grant) => { if (mine === asked) setLoad({ status: "ready", grant }); },
      (err: unknown) => {
        if (mine !== asked) return;
        setLoad(unavailable(err) ? { status: "unavailable" } : { status: "error", message: messageOf(err) });
      },
    );
  };

  /** Sends one change; the answer is the grant as it now is. Answers whether it was saved. */
  const change = async (c: CoreGrantChange): Promise<boolean> => {
    if (busy()) return false;
    setBusy(true);
    setError(null);
    const mine = ++asked;
    try {
      const grant = await connection.request("settings.changeCoreGrant", { workspace: props.workspace.slug, change: c });
      if (mine === asked) setLoad({ status: "ready", grant });
      return true;
    } catch (err) {
      if (mine === asked) {
        if (unavailable(err)) setLoad({ status: "unavailable" });
        else setError(grantErrorText(err, messageOf));
      }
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
  onCleanup(() => { document.removeEventListener("visibilitychange", onVisible); });

  const grant = () => {
    const l = load();
    return l.status === "ready" ? l.grant : null;
  };
  const failed = () => {
    const l = load();
    return l.status === "error" ? l.message : null;
  };

  return (
    <section class={CARD} id="core-grant" aria-labelledby="core-grant-h" aria-busy={load().status === "loading" || busy()}>
      <div>
        <h2 id="core-grant-h">Commands</h2>
        <p class="text-xs text-muted">
          The programs the Assistant may run in {props.workspace.name} with <span class="font-mono">papote.run_trimmed</span>,
          and the hosts those commands may reach. They run as you, outside any sandbox. <b>Always allow</b> on a refusal
          card adds here.
        </p>
      </div>
      <Switch>
        <Match when={load().status === "loading"}>
          <output class="flex items-center gap-2 text-xs text-muted"><Loader size={16} decorative /> Loading the grant…</output>
        </Match>
        <Match when={load().status === "unavailable"}>
          <output class="block text-xs text-muted" data-core-grant="unavailable">{COMMANDS_UNAVAILABLE}</output>
        </Match>
        <Match when={failed()}>
          {(m) => (
            <div class="flex flex-wrap items-center gap-2">
              <p class="m-0 text-xs text-bad-text" role="alert">The grant could not be read: {m()}</p>
              <Button data-action="core-grant-retry" onPress={() => { read(); }}>Try again</Button>
            </div>
          )}
        </Match>
        <Match when={grant()}>
          {(g) => (
            <>
              <Programs grant={g()} busy={busy()} onChange={change} />
              <Hosts grant={g()} busy={busy()} onChange={change} />
            </>
          )}
        </Match>
      </Switch>
      <Show when={error()}>{(m) => <p class="text-xs text-bad-text" role="alert" data-core-grant-error="">{m()}</p>}</Show>
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>Kept on this computer, in Papote's own database, not in {props.workspace.name}'s files.</span>
      </div>
    </section>
  );
}

type Change = (c: CoreGrantChange) => Promise<boolean>;

function Programs(props: { grant: CoreGrantView; busy: boolean; onChange: Change }) {
  const names = () => props.grant.programs.map((p) => p.name);
  return (
    <div class="flex flex-col gap-2" data-core-grant="programs">
      <h3 class="m-0 text-sm font-semibold" id="core-programs-h"><Glyph name="square-terminal" /> Programs</h3>
      <Show when={props.grant.programs.length > 0} fallback={<p class="m-0 text-xs text-muted">No program yet: the Assistant can run none here.</p>}>
        <ul class={GRANT_LIST} aria-labelledby="core-programs-h">
          <For each={props.grant.programs}>
            {(p) => (
              <li class={GRANT_ROW} data-program={p.name}>
                <span class={GRANT_ROW_MAIN}>
                  <span class={PCHIP}>{p.name}</span>
                  <span class={PLABELS}>
                    <span class={PLABEL}>{RUNS_AS_YOU}</span>
                    <Show when={p.large}>{(large) => <span class={PLABEL_BIG} data-large={large()}>{LARGE_WORDS[large()]}</span>}</Show>
                  </span>
                  <Show
                    when={p.path}
                    fallback={<span class="text-muted italic">not found on PATH when granted: a command naming it fails</span>}
                  >
                    {(path) => <span class="min-inline-0 font-mono text-[0.7rem] text-muted [overflow-wrap:anywhere]">{path()}</span>}
                  </Show>
                </span>
                <IconButton
                  icon="trash-2"
                  label={`Remove ${p.name}`}
                  size="small"
                  disabled={props.busy}
                  data-action="remove-program"
                  onPress={() => void props.onChange({ removePrograms: [p.name] })}
                />
              </li>
            )}
          </For>
        </ul>
      </Show>
      <AddEntry
        id="core-add-program"
        label="Program to allow"
        placeholder="cargo"
        busy={props.busy}
        check={(text) => programEntry(text, names())}
        onAdd={(name) => props.onChange({ addPrograms: [name] })}
      />
    </div>
  );
}

function Hosts(props: { grant: CoreGrantView; busy: boolean; onChange: Change }) {
  return (
    <div class="flex flex-col gap-2" data-core-grant="network">
      <h3 class="m-0 text-sm font-semibold" id="core-network-h"><Glyph name="globe" /> Network</h3>
      <Show when={props.grant.network.length > 0} fallback={<p class="m-0 text-xs text-muted">No host yet: commands reach none through Papote's proxy.</p>}>
        <ul class={GRANT_LIST} aria-labelledby="core-network-h">
          <For each={props.grant.network}>
            {(host) => (
              <li class={GRANT_ROW} data-host={host}>
                <span class={GRANT_ROW_MAIN}><span class={PCHIP}>{host}</span></span>
                <IconButton
                  icon="trash-2"
                  label={`Remove ${host}`}
                  size="small"
                  disabled={props.busy}
                  data-action="remove-host"
                  onPress={() => void props.onChange({ removeNetwork: [host] })}
                />
              </li>
            )}
          </For>
        </ul>
      </Show>
      <AddEntry
        id="core-add-host"
        label="Host to allow"
        placeholder="https://crates.io"
        busy={props.busy}
        check={(text) => networkEntry(text, props.grant.network)}
        onAdd={(entry) => props.onChange({ addNetwork: [entry] })}
      />
      <p class="m-0 text-xs text-muted">
        The proxy is advisory: a program that ignores its proxy variables is not held back by this list.
      </p>
    </div>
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
      <Button type="submit" icon="plus" disabled={props.busy} data-action={`${props.id}-submit`}>Add</Button>
      <Show when={error()}>{(m) => <p class="m-0 basis-full text-xs text-bad-text" id={`${props.id}-error`}>{m()}</p>}</Show>
    </form>
  );
}
