// Settings › Marketplace › Advanced (mockup settings-marketplace's `#adv-body`; wiki: Updates and
// distribution › Sources and the remote catalogue, build step 5): the sources in priority order,
// then the plugin update policy and when to check. The rows come from `plugin.sources`, read again
// on each `plugin.sourcesChanged` (pluginSources.ts); the local folder this build was started with
// is drawn first by the shell (LocalFolderRow) only while the server does not list it (an older
// server): a current one lists it as a derived local-folder row.
//
// Add a source opens its form under the list (SourceAddForm); once added, a line names the new
// source until dismissed, and its row comes with `plugin.sourcesChanged`. The form comes back open,
// as typed, until added or cancelled (sourceAddKept.ts).
//
// Departures from the mockup: the notes "Not
// sources: Built in, From a file" and a row's own words about its plugins ("Below the Papote
// catalogue…") are left out, as nothing feeds them yet.

import type { SourceView } from "@bindings/SourceView";
import { For, Match, Show, Switch, createEffect, createSignal, on, onCleanup, untrack } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { dismissRemoved, loadSources, sourcesState, watchSources } from "../../state/pluginSources";
import { pluginUpdatesOn, remoteOn } from "../../state/experimental";
import { xp } from "../../state/experimentalStrings";
import { advancedHint, listsCommandLineFolder } from "../../state/sourceRows";
import { sx } from "../../state/sourceStrings";
import { Advanced } from "./Advanced";
import { createNow } from "./now";
import { ExperimentalNote } from "./ExperimentalNote";
import { LocalFolderRow } from "./LocalFolderRow";
import { PluginUpdatesSection } from "./PluginUpdatesSection";
import { SourceAddForm } from "./SourceAddForm";
import { sourceAddDraft, sourceEditDraft } from "./sourceAddKept";
import { SourceEditDialog } from "./SourceEditDialog";
import { SourceRemoveDialog } from "./SourceRemoveDialog";
import { SourceRow } from "./SourceRow";
import { Button, Glyph, IconButton } from "../lib";
import { ADV_SEC, NOTE_LINE } from "./look";
import { LOADING_LINE } from "../look";
import { BADGE_ACCENT, MK_HEADROW, MK_LIST, MK_ROW_ERR, MK_SRC_H, MK_STATUS } from "./marketLook";

export function MarketplaceAdvanced(props: {
  open: boolean;
  onToggle: (open: boolean) => void;
  /** The keys of the plugins found in the plugin folder (ids, `folder:<name>`); null while they load. */
  found: readonly string[] | null;
  /** A plugin's name from its key, for the lines that name it. */
  nameOf: (key: string) => string;
  /** The names of the plugins whose installed version came from source `id`. */
  installedFrom: (id: string) => string[];
  /** The workspace whose frame Settings keeps, for the link to Experimental. */
  workspace: string;
  /** The Sources heading, which the empty result's button focuses. */
  sourcesRef: (el: HTMLHeadingElement) => void;
}) {
  onCleanup(watchSources());
  const now = createNow();
  const [removing, setRemoving] = createSignal<SourceView | null>(null);
  const [editing, setEditing] = createSignal<SourceView | null>(null);
  // Whether Add a source is open is kept with its fields (sourceAddKept.ts): closing it drops them.
  const addOpen = () => sourceAddDraft.get("open") === "1";
  const setAddOpen = (open: boolean) => { if (open) sourceAddDraft.set("open", "1"); else sourceAddDraft.clear(); };
  const [added, setAdded] = createSignal<string | null>(null);
  let addButton: HTMLButtonElement | undefined;
  const closeAdd = () => {
    setAddOpen(false);
    addButton?.focus();
  };
  const onAdded = (view: SourceView) => {
    setAdded(view.kind === "local-folder" ? sx("add.doneLocal", { name: view.name }) : sx("add.done", { name: view.name }));
    closeAdd();
  };
  // An Edit dialog left half typed comes back open on its source; a source gone takes its draft with it.
  createEffect(() => {
    const id = sourceEditDraft.get("source");
    if (id === "" || editing() !== null || sourcesState.load.status !== "ready") return;
    const view = sourcesState.sources.find((s) => s.id === id);
    untrack(() => { if (view === undefined) sourceEditDraft.clear(); else setEditing(view); });
  });
  // A flag turned off under an open form: its kinds may no longer be on offer, so it closes.
  createEffect(on(remoteOn, (remote) => { if (!remote) setAddOpen(false); }, { defer: true }));
  const ready = () => sourcesState.load.status === "ready";
  // The shell draws the folder this build was started with only while the server does not list it (an older server).
  const drawnFolder = () => !listsCommandLineFolder(sourcesState.sources);
  const extraRows = () => (drawnFolder() ? 1 : 0);
  const hint = () => {
    if (!remoteOn()) return sx("hint.local");
    const sources = ready() ? sourcesState.sources : null;
    return advancedHint(sources, sourcesState.updates, extraRows(), pluginUpdatesOn());
  };

  return (
    <Advanced hint={hint()} open={props.open} onToggle={(open) => { props.onToggle(open); }}>
      <section class={ADV_SEC} id="sources" aria-labelledby="src-h">
        <div class={MK_HEADROW}>
          <div>
            <h3 id="src-h" class={MK_SRC_H} tabindex="-1" ref={(el) => { props.sourcesRef(el); }}>
              {sx("src.title")}
            </h3>
            <p class="text-xs text-muted">
              <LedeWithBadge />
            </p>
          </div>
          <Button
            ref={(el: HTMLButtonElement) => { addButton = el; }}
            tone="primary"
            aria-expanded={addOpen() ? "true" : "false"}
            aria-controls="src-add"
            data-action="add-source"
            onPress={() => { setAdded(null); setAddOpen(true); }}
          >
            {sx("src.add")}
          </Button>
        </div>

        <ol class={MK_LIST} aria-label={sx("src.listLabel")} data-sources-load={sourcesState.load.status}>
          <Show when={drawnFolder()}>
            <LocalFolderRow found={props.found} nameOf={(key) => props.nameOf(key)} />
          </Show>
          <For each={sourcesState.sources}>
            {(view, i) => <SourceRow view={view} rank={i() + 1 + extraRows()} now={now()} onRemove={setRemoving} onEdit={setEditing} nameOf={(key) => props.nameOf(key)} />}
          </For>
        </ol>
        {/* Remote marketplace off (Settings › Experimental): only sources on this computer are listed; one quiet line for the rest. */}
        <Show when={!remoteOn()}>
          <ExperimentalNote text={xp("off.remote")} workspace={props.workspace} flag="remoteMarketplace" />
        </Show>
        <Switch>
          <Match when={remoteOn() && sourcesState.load.status === "loading" && sourcesState.sources.length === 0}>
            <output class={LOADING_LINE}>{sx("src.loading")}</output>
          </Match>
          <Match when={sourcesState.load.status === "error" ? sourcesState.load : false}>
            {(failed) => (
              <p class={MK_STATUS} role="alert" data-part="sources-error">
                <span class={MK_ROW_ERR}>{sx("src.failed", { message: failed().message })}</span>
                <Button data-action="sources-retry" onPress={() => void loadSources()}>{sx("src.retry")}</Button>
                <InvestigateError surface="settings" area="Marketplace sources" message={sx("src.failed", { message: failed().message })} />
              </p>
            )}
          </Match>
        </Switch>
        <Show when={addOpen()}>
          <SourceAddForm onClose={closeAdd} onAdded={onAdded} />
        </Show>
        <Show when={added()}>
          {(text) => (
            <output class={MK_STATUS} data-part="source-added">
              <span>{text()}</span>
              <IconButton icon="x" label={sx("rm.dismiss")} onPress={() => setAdded(null)} />
            </output>
          )}
        </Show>
        <Show when={sourcesState.removed}>
          {(note) => (
            <output class={MK_STATUS} data-part="source-removed">
              <span>{note().text}</span>
              <For each={note().warnings}>{(w) => <span class="text-muted">{sx("rm.warning", { warning: w })}</span>}</For>
              <IconButton icon="x" label={sx("rm.dismiss")} onPress={dismissRemoved} />
            </output>
          )}
        </Show>
        <Show when={removing()}>
          {(view) => (
            <SourceRemoveDialog
              view={view()}
              installedFrom={props.installedFrom(view().id)}
              nameOf={(id) => props.nameOf(id)}
              onClose={() => setRemoving(null)}
            />
          )}
        </Show>

        <Show when={editing()}>
          {(view) => <SourceEditDialog view={view()} onClose={() => setEditing(null)} />}
        </Show>

        <Show when={remoteOn()}>
          <div class={NOTE_LINE}>
            <Glyph name="globe" />
            <span>{sx("src.offline")}</span>
          </div>
        </Show>
      </section>
      {/* Plugin updates need only the Updates flag: their sources are checked whatever Remote marketplace says. */}
      <Show when={pluginUpdatesOn()}>
        <PluginUpdatesSection now={now()} />
      </Show>
    </Advanced>
  );
}

/** The Sources lede, with the Papote badge drawn where its `{badge}` is. */
function LedeWithBadge() {
  const [before, after] = sx("src.lede").split("{badge}");
  return (
    <>
      {before}
      <Show when={after !== undefined}>
        <span class={BADGE_ACCENT}>Papote</span>
        {after}
      </Show>
    </>
  );
}
