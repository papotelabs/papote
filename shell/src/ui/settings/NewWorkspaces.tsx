// Settings › General › New workspaces (wiki: Updates and distribution › Settings › General; mockup
// generic/settings-general.html): the folder the Assistant makes a workspace's folder in, or clones
// into. The same PathField as Settings › This workspace › Folder. Instance-wide and not tied to the
// Updates flag. A refused path shows the server's message under the field.

import { Show, createSignal, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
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
} from "../../state/generalSettings";
import { Button, PathField } from "../lib";
import { NMETA } from "../look";
import { CARD, SETROW_STACK, WS_ACTIONS, WS_FOLDER_FIELD } from "./look";
import { nwt } from "./newWorkspacesStrings";

export function NewWorkspaces() {
  const [draft, setDraft] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  const [done, setDone] = createSignal<string | null>(null);
  const browser = shellBrowser();
  const saved = () => generalView()?.newWorkspacesFolder ?? null;

  const loadError = () => {
    const l = generalLoad();
    return l.status === "error" ? l.message : null;
  };

  onMount(startGeneral);

  const edit = (text: string) => { setDraft(text); setError(null); setDone(null); };

  const send = async (useDefault: boolean) => {
    if (saving()) return;
    setError(null);
    setDone(null);
    setSaving(true);
    const outcome = await saveNewWorkspaces(draft(), saved(), useDefault, setNewWorkspacesFolder);
    setSaving(false);
    switch (outcome.kind) {
      case "invalid":
        setError(outcome.error);
        return;
      case "failed":
        setError(outcome.message);
        return;
      case "unchanged":
        setDraft(null);
        setDone(nwt("unchanged"));
        return;
      case "saved":
        setDraft(null);
        setDone(nwt(outcome.folder === null ? "defaulted" : "saved"));
    }
  };

  return (
    <form
      class={CARD}
      id="new-workspaces"
      aria-labelledby="nw-h"
      data-settings-card="new-workspaces"
      novalidate
      onSubmit={(e) => { e.preventDefault(); void send(false); }}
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
            <Button size="large" data-action="retry-new-workspaces" onPress={() => void loadGeneral()}>{nwt("retry")}</Button>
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
                  name="newWorkspacesFolder"
                  data-setting="newWorkspacesFolder"
                  placeholder={defaultPlaceholder(view())}
                  aria-describedby={error() ? "nw-hint nw-error" : "nw-hint"}
                  aria-invalid={error() ? "true" : undefined}
                  value={fieldText(draft(), view().newWorkspacesFolder)}
                  start={view().newWorkspacesFolder ?? view().defaultNewWorkspacesFolder ?? undefined}
                  onInput={edit}
                  onChange={(pick) => { if (pick.kind !== null) edit(pick.path); }}
                />
                <Show when={error()}>
                  {(m) => <><p class="text-xs text-bad-text" role="alert" id="nw-error" data-save-error="">{m()}</p><InvestigateError surface="settings" area="New workspaces" message={m()} /></>}
                </Show>
              </div>
            </div>
            <p class={NMETA} id="nw-hint">{nwt("hint")}</p>
            <div class={WS_ACTIONS}>
              <Button type="submit" tone="primary" size="large" disabled={saving()} data-action="save-new-workspaces">
                {saving() ? nwt("saving") : nwt("save")}
              </Button>
              <Button
                size="large"
                disabled={saving() || !canUseDefault(view().newWorkspacesFolder)}
                data-action="default-new-workspaces"
                onPress={() => void send(true)}
              >
                {nwt("useDefault")}
              </Button>
              <output class="block text-xs text-muted">{done() ?? ""}</output>
            </div>
          </>
        )}
      </Show>
    </form>
  );
}
