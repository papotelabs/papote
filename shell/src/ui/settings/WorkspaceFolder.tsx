// Settings › This workspace › Folder (wiki: Plugin sandbox › The workspace folder and the data
// folders). Shows the snapshot's `workspace.folder`; a path typed and committed with Enter or chosen
// in the picker is saved at once with one `settings.set` (state/fieldSaves.ts). Leaving the field
// (a click on Browse) never saves typed text: while it differs from the folder, a hint says it is
// not saved and no "Saved." shows. Escape puts the folder in use back; Clear asks first, then sends
// `folder: null`. The new folder comes back as the topic's `set ["workspace","folder"]` patch, which
// this reads; until it does, the folder just saved shows. A refused path shows the server's message
// as it is. Another workspace in `?ws=`, or leaving the page, sends nothing typed: the field is made
// again for the new workspace. Text typed and not committed is kept per workspace and comes back
// in the field, still unsaved (state/kept.ts).

import type { Workspace } from "@bindings/Workspace";
import { For, Show, createEffect, createSignal, on, untrack } from "solid-js";
import { keptRead, keptStore } from "../../state/kept";
import { InvestigateError } from "../InvestigateButton";
import { messageOf, setSettings } from "../../state/client";
import { createFieldSaves, type FieldOutcome } from "../../state/fieldSaves";
import { fragment } from "../../state/router";
import { HOST_OS } from "../../state/unusable";
import { folderFieldText, folderPlaceholder, pendingAfterSave, saveFolder, shownFolder, type FolderOutcome } from "../../state/workspaceFolder";
import { shellBrowser } from "../../state/fs";
import { Button, PathField } from "../lib";
import { Confirm } from "../lib/feedback/Feedback";
import { CARD, SETROW_STACK, WS_ACTIONS, WS_FOLDER_FIELD, WS_FOLDER_NOW } from "./look";
import { NMAIN } from "../look";
import { SaveStatusLine, lostToast } from "./SaveStatus";
import { sst } from "./saveStatusStrings";
import { tw } from "./thisWorkspaceStrings";

/** The address fragment the plugin warnings link here with (UnusableNote's folderSettingHref), without `#`. */
const ANCHOR = "workspace-folder";
/** A path typed and not committed, per workspace: it comes back in the field, never saved by itself. */
const folderTyped = keptStore<string | null>("settings.folder.typed", null, keptRead.text(4000), { scope: "workspace", draft: true });

type Folder = { folder: string | null };
interface Place { slug: string; name: string; folder: string | null }

/** A save's outcome as the field's: any failure is said under the field, as the server worded it. */
function outcomeOf(outcome: FolderOutcome): FieldOutcome {
  switch (outcome.kind) {
    case "invalid": return outcome;
    case "failed": return { kind: "refused", error: messageOf(outcome.error) };
    default: return outcome;
  }
}

export function WorkspaceFolder(props: { workspace: Workspace }) {
  // A snapshot from a server older than the field has none: read it as not set.
  const saved = () => props.workspace.folder ?? null;
  /** The folder Clear asks about, while its question is open. */
  const [clearing, setClearing] = createSignal<string | null>(null);
  /** What was typed in the field since it was last committed or put back; null when nothing was. Kept per workspace, never sent by itself. */
  const typed = () => folderTyped.get(props.workspace.slug);
  const setTyped = (v: string | null) => { if (v === null) folderTyped.forget(props.workspace.slug); else folderTyped.set(props.workspace.slug, v); };
  const form = createFieldSaves<{ folder: string }, Place, Folder>({
    place: () => ({ slug: props.workspace.slug, name: props.workspace.name, folder: saved() }),
    samePlace: (a, b) => a.slug === b.slug,
    valuesOf: (p) => ({ folder: p.folder }),
    save: async (_key, draft, at) =>
      outcomeOf(await saveFolder(at.place.slug, draft, at.values.folder, false, (slug, patch) => at.send(patch, () => setSettings(slug, patch)))),
    lost: (_key, error, place) => {
      lostToast(`${place.slug}:folder`, sst("lost", { field: tw("folder.title"), workspace: place.name, reason: error }), error);
    },
    onPlace: () => { setClearing(null); },
  });

  // Reached from a plugin's "Set the folder" link, at once or later on the same page: brought into
  // view, its field focused (the page rings the card, SettingsView).
  let input: HTMLInputElement | undefined;
  createEffect(on(fragment, (f) => {
    if (f !== ANCHOR) return;
    input?.scrollIntoView({ block: "center" });
    input?.focus({ preventScroll: true });
  }));

  /** The folder a save sent or the server took, while the snapshot does not have it yet; `""` once cleared. */
  const pending = () => pendingAfterSave(form.values().folder, saved());
  const current = () => shownFolder(pending(), saved());
  const error = () => form.error("folder");
  const fieldText = () => folderFieldText(form.draft("folder") ?? null, pending(), saved());
  /** Text typed and not committed (Enter, a pick): never sent on its own, and no "Saved." while it stands. */
  const unsaved = () => { const t = typed(); return t !== null && t !== fieldText(); };
  const browser = shellBrowser();

  /**
   * Clear, once the person confirmed: the newest save of the field, sent after any under way (a
   * path typed then left for Clear is saved first, and Clear wins). Should the folder in use be
   * another than the one asked about by then, the question is asked again about it.
   */
  const confirmed = () => {
    const asked = clearing();
    setClearing(null);
    const now = current();
    if (asked === null || now === null) return;
    if (asked !== now) {
      setClearing(now);
      return;
    }
    form.act("folder", async (at) => outcomeOf(await saveFolder(at.place.slug, null, at.values.folder, true, (slug, patch) => at.send(patch, () => setSettings(slug, patch)))));
  };

  return (
    <form class={CARD} id="workspace-folder" aria-labelledby="folder-h" novalidate onSubmit={(e) => { e.preventDefault(); }}>
      <div>
        <h2 id="folder-h">{tw("folder.title")}</h2>
        <p class="text-xs text-muted" id="folder-hint">{tw("folder.intro")}</p>
      </div>
      <div class={SETROW_STACK}>
        <div class={NMAIN}>
          <b>{tw("folder.current")}</b>
          <span class={WS_FOLDER_NOW} data-folder-current="">
            <Show when={current()} fallback={<span class="text-muted">{tw("folder.none")}</span>}>
              {(path) => <>{path()}</>}
            </Show>
          </span>
        </div>
      </div>
      <div class={WS_FOLDER_FIELD}>
        {/* The shell's own picker: the whole machine the server runs on. A path chosen, or typed and
            committed, is saved at once; the server checks it. */}
        {/* Keyed by the workspace: what was typed for one never shows in the next one's field. */}
        <For each={[props.workspace.slug]}>
          {() => {
            // The text left typed comes back in the field, until committed or put back.
            const [restored, setRestored] = createSignal(untrack(typed));
            return (
            <PathField
              ref={(el) => { input = el; }}
              id="folder-input"
              label={tw("folder.path")}
              mode="folder"
              browser={browser}
              verify={false}
              saveAtOnce
              enterOnly
              name="folder"
              data-setting="folder"
              placeholder={folderPlaceholder(HOST_OS)}
              aria-describedby={error() ? "folder-hint folder-error" : "folder-hint"}
              aria-invalid={error() ? "true" : undefined}
              value={restored() ?? fieldText()}
              start={current() ?? undefined}
              onInput={(v) => { setTyped(v); }}
              onChange={(pick) => { setTyped(null); setRestored(null); form.set("folder", pick.path); }}
              onRevert={() => { setTyped(null); setRestored(null); return form.revert("folder"); }}
            />
            );
          }}
        </For>
      </div>
      <div class={WS_ACTIONS}>
        <Show when={current() !== null}>
          <Button
            aria-haspopup="dialog"
            data-action="clear-workspace-folder"
            onPress={() => { setClearing(current()); }}
          >
            {tw("folder.clear")}
          </Button>
        </Show>
        {/* Clear acts on what the person read in the question: the folder shown when it was asked. */}
        <Confirm
          open={clearing() !== null}
          title={tw("folder.clearTitle", { workspace: props.workspace.name })}
          text={tw("folder.clearText", { workspace: props.workspace.name, folder: clearing() ?? "" })}
          confirmLabel={tw("folder.clear")}
          data-node="clear-workspace-folder"
          onConfirm={confirmed}
          onClose={() => { setClearing(null); }}
        />
        <Show when={error()}>
          {(m) => <><p class="text-xs text-bad-text" role="alert" id="folder-error" data-save-error="">{m()}</p><InvestigateError surface="settings" area="Workspace: folder" message={m()} /></>}
        </Show>
        <SaveStatusLine status={unsaved() ? null : form.status()} data-save-status={ANCHOR} />
      </div>
    </form>
  );
}
