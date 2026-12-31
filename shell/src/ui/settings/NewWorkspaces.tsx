// Settings › General › New workspaces (wiki: Updates and distribution › Settings › General; mockup
// generic/settings-general.html): the folder the Assistant makes a workspace's folder in, or clones
// into. The same PathField as Settings › This workspace › Folder: a path typed and committed (the
// field left, Enter) or chosen is saved at once with `general.set` (state/fieldSaves.ts); Escape
// puts the folder in use back; Use default sends `null` at once. Instance-wide and not tied to the
// Updates flag. A refused path shows the server's message under the field.

import { Show, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { createFieldSaves, type FieldOutcome, type SaveAt } from "../../state/fieldSaves";
import { shellBrowser } from "../../state/fs";
import {
  canUseDefault,
  defaultPlaceholder,
  fieldText,
  generalLoad,
  generalView,
  loadGeneral,
  saveNewWorkspaces,
  setNewWorkspacesFolder,
  startGeneral,
  type NewWorkspacesOutcome,
} from "../../state/generalSettings";
import { Button, PathField } from "../lib";
import { NMETA } from "../look";
import { CARD, SETROW_STACK, WS_ACTIONS, WS_FOLDER_FIELD } from "./look";
import { nwt } from "./newWorkspacesStrings";
import { SaveStatusLine, lostToast } from "./SaveStatus";
import { sst } from "./saveStatusStrings";

type Folder = { folder: string | null };

/** A save's outcome as the field's: a refusal is said under the field, as the server worded it. */
function outcomeOf(outcome: NewWorkspacesOutcome): FieldOutcome {
  return outcome.kind === "failed" ? { kind: "refused", error: outcome.message } : outcome;
}

/** Sends `draft` (null with `useDefault`) after the saves before it, the folder shown meanwhile. */
async function send(draft: string | null, useDefault: boolean, at: SaveAt<Folder, Folder>): Promise<FieldOutcome> {
  return outcomeOf(await saveNewWorkspaces(draft, at.values.folder, useDefault, (folder) => at.send({ folder }, () => setNewWorkspacesFolder(folder))));
}

export function NewWorkspaces() {
  const browser = shellBrowser();
  const saved = () => generalView()?.newWorkspacesFolder ?? null;
  // One place, this Papote: nothing to move to, only a page closing with text typed.
  const form = createFieldSaves<{ folder: string }, Folder, Folder>({
    place: () => ({ folder: saved() }),
    samePlace: () => true,
    valuesOf: (p) => p,
    save: (_key, draft, at) => send(draft, false, at),
    lost: (_key, error) => { lostToast("new-workspaces", sst("lostGeneral", { field: nwt("label"), reason: error }), error); },
  });
  const error = () => form.error("folder");
  const shown = () => form.values().folder;

  const loadError = () => {
    const l = generalLoad();
    return l.status === "error" ? l.message : null;
  };

  onMount(startGeneral);

  return (
    <form
      class={CARD}
      id="new-workspaces"
      aria-labelledby="nw-h"
      data-settings-card="new-workspaces"
      novalidate
      onSubmit={(e) => { e.preventDefault(); }}
    >
      <div>
        <h2 id="nw-h">{nwt("title")}</h2>
        <p class={NMETA}>{nwt("intro")}</p>
      </div>
      <Show when={generalLoad().status === "loading"}>
        <output class={`${NMETA} block`}>{nwt("loading")}</output>
      </Show>
      <Show when={loadError()}>
        {(message) => (
          <div class={WS_ACTIONS}>
            <p class="text-xs text-bad-text" role="alert">{nwt("loadFailed", { message: message() })}</p>
            <InvestigateError surface="settings" area="New workspaces" message={nwt("loadFailed", { message: message() })} />
            <Button data-action="retry-new-workspaces" onPress={() => void loadGeneral()}>{nwt("retry")}</Button>
          </div>
        )}
      </Show>
      <Show when={generalView()}>
        {(view) => (
          <>
            <div class={SETROW_STACK}>
              <div class={WS_FOLDER_FIELD}>
                <PathField
                  id="new-workspaces-input"
                  label={nwt("label")}
                  mode="folder"
                  browser={browser}
                  verify={false}
                  saveAtOnce
                  name="newWorkspacesFolder"
                  data-setting="newWorkspacesFolder"
                  placeholder={defaultPlaceholder(view())}
                  aria-describedby={error() ? "nw-hint nw-error" : "nw-hint"}
                  aria-invalid={error() ? "true" : undefined}
                  value={fieldText(form.draft("folder") ?? null, shown())}
                  start={shown() ?? view().defaultNewWorkspacesFolder ?? undefined}
                  onInput={(v) => { form.note("folder", v); }}
                  onChange={(pick) => { form.set("folder", pick.path); }}
                  onRevert={() => form.revert("folder")}
                />
                <Show when={error()}>
                  {(m) => <><p class="text-xs text-bad-text" role="alert" id="nw-error" data-save-error="">{m()}</p><InvestigateError surface="settings" area="New workspaces" message={m()} /></>}
                </Show>
              </div>
            </div>
            <p class={NMETA} id="nw-hint">{nwt("hint")}</p>
            <div class={WS_ACTIONS}>
              <Button
                disabled={!canUseDefault(shown())}
                data-action="default-new-workspaces"
                onPress={() => { form.act("folder", (at) => send(null, true, at)); }}
              >
                {nwt("useDefault")}
              </Button>
              <SaveStatusLine status={form.status()} data-save-status="new-workspaces" />
            </div>
          </>
        )}
      </Show>
    </form>
  );
}
