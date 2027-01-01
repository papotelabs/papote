// The editor of one preset (wiki: Prepared conversations › Screens › 3 and 3b): its name, icon,
// where it shows (PreparedPlaces), setup (PreparedSetup, no approval level), the Jinja prompt
// (PreparedPrompt, checked live by the core's `prepared.check`) and the input variables
// (PreparedInputs). Save and Test start stay off until the current template was checked valid;
// Save asks first when an env name looks like a secret the saved preset did not already name;
// Test start opens the Start dialog on the form as it is, sending nothing. Saving goes back to the
// list; so do Cancel, Escape and the frame's crumb (useSubPlace), asking first when something was
// changed (places and inputs included). It starts from the draft kept of it, when there is one, and
// tells the page each change to keep (PreparedConversations.tsx, preparedKept.ts).

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { Workspace } from "@bindings/Workspace";
import { For, Show, createEffect, createMemo, createSignal, createUniqueId, on, onCleanup, onMount, untrack } from "solid-js";
import { createStore, reconcile, unwrap } from "solid-js/store";
import type { PreparedCheckParams, PreparedCheckResult } from "../../api/preparedWire";
import { listText } from "../../state/catalog";
import { createTemplateCheck } from "../../state/preparedCheck";
import { openStartDialog } from "../../state/preparedDialog";
import {
  PRESET_ICONS, checkForm, checkKey, draftOf, draftPresetOf, formKey, formOf, sampleFacts, secretsToConfirm, sharedFacts, withProvider,
  type FormField, type PresetForm,
} from "../../state/preparedForm";
import { checkInputs } from "../../state/preparedInputs";
import { OWN } from "../../state/preparedMenu";
import { coreFacts, placeLabel, type PlaceOption } from "../../state/preparedSettings";
import { pst, pstCount } from "../../state/preparedSettingsStrings";
import { InvestigateError } from "../InvestigateButton";
import { Button, Glyph, IconButton, TextField } from "../lib";
import { Confirm } from "../lib/feedback/Feedback";
import { NOTICE } from "../look";
import { PAGE_HEAD, PAGE_TITLE } from "./look";
import { PreparedInputs } from "./PreparedInputs";
import { PreparedPlaces } from "./PreparedPlaces";
import { PreparedPrompt, type PromptMode } from "./PreparedPrompt";
import { PreparedSetup } from "./PreparedSetup";
import {
  PC_CARD, PC_COLUMN, PC_EDIT, PC_ERR, PC_FIELD, PC_FOOT, PC_FORM, PC_ICONS, PC_ICON_BTN, PC_LBL, PC_NOTE, PC_PLUGNOTE, PC_SPACER, PC_SPLIT,
} from "./preparedLook";
import { useSubPlace } from "./SettingsCrumbs";

/** The words of an icon choice: its name, readable. */
const iconName = (icon: string) => icon.replaceAll("-", " ");

/** The fields in the order they are drawn: Save with faults goes to the first. */
const FIELD_ORDER: readonly FormField[] = ["title", "places", "agent", "provider", "model", "prompt"];

/** Whether an Escape pressed on `target` is another part's: a select, an open menu, list box or dialog. */
function escapeTakenBy(target: EventTarget | null): boolean {
  return target instanceof Element && (target.tagName === "SELECT" || target.closest("dialog, [role=menu], [role=listbox], [data-overlay]") !== null);
}

/** A copy of a form, its inputs too, to keep as a starting point while the store moves. */
const copyForm = (f: PresetForm): PresetForm => ({ ...f, places: [...f.places], inputs: f.inputs.map((i) => ({ ...i })) });

export function PreparedEditor(props: {
  /** The preset edited; null for a new one of the person's own. */
  preset: PreparedPreset | null;
  /** A new one's starting form ("Start from an example"); the default form when absent. */
  initial?: PresetForm;
  workspace: Workspace;
  places: readonly PlaceOption[];
  /** The plugin's name, for a plugin's preset. */
  pluginName: string | null;
  options: ChoiceOptions | null;
  optionsError: string | null;
  busy: boolean;
  /** Why the last save or reset failed. */
  error: string | null;
  /** The core's template check. */
  check: (params: PreparedCheckParams) => Promise<PreparedCheckResult>;
  onSave: (form: PresetForm) => void;
  onReset: () => void;
  onCancel: () => void;
  /** Lends the page the editor's way out, which asks first when something was changed; null once it closes. */
  registerLeave?: (leave: ((then: () => void) => void) | null) => void;
  /** The unsaved form kept from the last time, which the editor starts from: it only refills the form. */
  draft?: PresetForm;
  /** The form at each change, to keep as a draft; null when it is back to what was opened. */
  onDraft?: (form: PresetForm | null) => void;
}) {
  const initial = untrack(() => copyForm(props.initial ?? formOf(props.preset)));
  const initialKey = formKey(initial);
  const [form, setForm] = createStore<PresetForm>(copyForm(untrack(() => props.draft) ?? initial));
  const [tried, setTried] = createSignal(false);
  /** What leaving goes on to once the person discards their changes; null while not asked. */
  const [discarding, setDiscarding] = createSignal<(() => void) | null>(null);
  /** The secret-looking env names a save waits on the person's word for. */
  const [secrets, setSecrets] = createSignal<string[] | null>(null);
  const uid = createUniqueId();
  const idOf = (field: string) => `pc-${field}-${uid}`;
  const errorId = (field: FormField) => idOf(`${field}-error`);
  const plugin = () => props.preset?.plugin ?? OWN;
  const ownPreset = () => plugin() === OWN;
  const optionOf = (place: string): PlaceOption =>
    props.places.find((p) => p.place === place) ?? { place, label: placeLabel(place), plugin: null, facts: coreFacts(place) };

  const errors = createMemo(() => checkForm(form, { options: props.options, initial }));
  const inputErrors = createMemo(() => checkInputs(form.inputs));
  const inputsOk = () => Object.keys(inputErrors()).length === 0;
  /** What the core checks, once the shell finds nothing wrong with the template's own fields. */
  const key = createMemo(() => (errors().prompt === undefined && errors().places === undefined && inputsOk() ? checkKey(props.preset, form) : null));
  const check = createTemplateCheck({
    workspace: () => props.workspace.slug,
    key,
    draft: () => draftOf(props.preset, unwrap(form)),
    preset: () => props.preset?.id,
    request: (params) => props.check(params),
  });
  /** The env names of the last valid check (the saved preset's at first): the warning keeps them while the next check runs. */
  const [env, setEnv] = createSignal<string[]>(untrack(() => [...(props.preset?.uses.env ?? [])]));
  createEffect(() => { const v = check.valid(); if (v) setEnv(v.uses.env); });
  const mode = (): PromptMode => {
    if (form.inputs.length > 0) return "dialog";
    const v = check.valid();
    return v === null ? "unknown" : v.needsDialog ? "dialog" : "composer";
  };
  const ready = () => !props.busy && check.valid() !== null;
  const shared = createMemo(() => sharedFacts(form.places.map(optionOf)));

  /** Shown once the field was touched or Save was pressed, so a new form does not open in red. */
  const errorOf = (field: FormField) => {
    if (field === "inputs") return undefined;
    const touched = tried() || JSON.stringify(form[field]) !== JSON.stringify(initial[field]);
    return touched ? errors()[field] : undefined;
  };
  const changed = () => formKey(unwrap(form)) !== initialKey;
  // Each change is kept as a draft, until saved or cancelled (the page drops it then).
  createEffect(on(() => formKey(form), (key) => { props.onDraft?.(key === initialKey ? null : copyForm(unwrap(form))); }, { defer: true }));

  let root: HTMLDivElement | undefined;
  let nameField: HTMLInputElement | undefined;
  onMount(() => { nameField?.focus(); });

  /** Focuses the first field at fault, scrolled to the middle so its error under it shows too. */
  const focusFirstFault = () => {
    const first = FIELD_ORDER.find((f) => errors()[f] !== undefined);
    const at = first === undefined
      ? (root?.querySelector<HTMLElement>("[data-input-editor] [aria-invalid=true]") ?? null)
      : (root?.querySelector<HTMLElement>(`[data-field="${first}"]`) ?? null);
    if (at === null) return;
    const field = at.matches("input, select, textarea, button") ? at : (at.querySelector<HTMLElement>("button, input") ?? at);
    field.scrollIntoView({ block: "center" });
    field.focus({ preventScroll: true });
  };
  const snapshot = () => copyForm(unwrap(form));
  const save = () => {
    setTried(true);
    if (props.busy) return;
    if (Object.keys(errors()).length > 0 || !inputsOk()) {
      focusFirstFault();
      return;
    }
    const valid = check.valid();
    if (valid === null) return;
    const asking = secretsToConfirm(valid.uses.env, props.preset?.uses.env ?? []);
    if (asking.length > 0) setSecrets(asking);
    else props.onSave(snapshot());
  };
  const testStart = () => {
    const valid = check.valid();
    const place = form.places[0];
    if (valid === null || place === undefined) return;
    const now = snapshot();
    openStartDialog({
      workspace: props.workspace.slug,
      place,
      facts: sampleFacts(optionOf(place), valid.uses.fact),
      preset: draftPresetOf(props.preset, now, valid),
      draft: draftOf(props.preset, now),
    });
  };
  /** Back to the list (Escape, Cancel, the crumb), asking first when something was changed. */
  const leave = (then: () => void = props.onCancel) => {
    if (changed()) setDiscarding(() => then);
    else then();
  };
  // The page leaves through it too (the Start dialog's "Edit this prepared conversation").
  onMount(() => { props.registerLeave?.(leave); });
  onCleanup(() => { props.registerLeave?.(null); });
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || e.defaultPrevented || e.isComposing || discarding() !== null || secrets() !== null || escapeTakenBy(e.target)) return;
    e.preventDefault();
    leave();
  };

  const title = () => (props.preset === null ? pst("edit.new") : props.preset.title);
  // The frame's crumb ends "Prepared conversations › <title>", its middle step this way back.
  useSubPlace(() => ({ here: title(), back: () => { leave(); }, action: "preset-back" }));
  const fieldError = (field: FormField) => (
    <Show when={errorOf(field)}>{(e) => <p class={PC_ERR} id={errorId(field)} data-field-error={field}>{e()}</p>}</Show>
  );

  return (
    <div ref={root} class={PC_EDIT} role="presentation" data-settings-page="prepared-conversations-edit" data-preset-editing={props.preset?.id ?? "new"} onKeyDown={onKeyDown}>
      <div class={PAGE_HEAD}>
        <div class={PAGE_TITLE}>
          <h1>{title()}</h1>
          <span class={PC_NOTE}>{pst("edit.scope", { workspace: props.workspace.name })}</span>
        </div>
        <p>{pst("edit.scope.note", { workspace: props.workspace.name })}</p>
      </div>

      <Show when={!ownPreset() && props.pluginName}>
        {(name) => (
          <div class={PC_PLUGNOTE}>
            <Glyph name="plug" />
            <span>
              {pst("edit.plugin", { plugin: name() })}
              <Show when={props.preset?.edited === true}>{" "}{pst("edit.plugin.reset", { plugin: name() })}</Show>
            </span>
          </div>
        )}
      </Show>
      <Show when={props.optionsError}>
        {(m) => <output class={`block ${NOTICE}`}>{pst("edit.options.error", { message: m() })}</output>}
      </Show>

      <section class={PC_CARD} aria-labelledby={idOf("h")}>
        <h2 id={idOf("h")} class="sr-only">{title()}</h2>
        <div class={PC_FORM}>
          <label class={PC_LBL} for={idOf("name")}>{pst("edit.name")}<small>{pst("edit.name.hint")}</small></label>
          <div class={PC_FIELD}>
            <TextField
              ref={(el: HTMLInputElement) => { nameField = el; }}
              id={idOf("name")}
              value={form.title}
              disabled={props.busy}
              aria-invalid={errorOf("title") !== undefined}
              aria-describedby={errorOf("title") !== undefined ? errorId("title") : undefined}
              data-field="title"
              onInput={(v) => { setForm("title", v); }}
              onSubmit={save}
            />
            {fieldError("title")}
          </div>

          <span class={PC_LBL} id={idOf("icon")}>{pst("edit.icon")}<small>{pst("edit.icon.hint")}</small></span>
          <fieldset class={`m-0 min-inline-0 border-0 p-0 ${PC_ICONS}`} aria-labelledby={idOf("icon")}>
            <For each={PRESET_ICONS}>
              {(icon) => (
                <IconButton icon={icon} label={iconName(icon)} class={PC_ICON_BTN} aria-pressed={form.icon === icon} disabled={props.busy} data-icon={icon} onPress={() => { setForm("icon", icon); }} />
              )}
            </For>
          </fieldset>

          <span class={PC_LBL} id={idOf("places")}>{pst("edit.places")}<small>{pst("edit.places.hint")}</small></span>
          <PreparedPlaces
            labelId={idOf("places")}
            options={props.places}
            chosen={form.places}
            fixed={!ownPreset()}
            disabled={props.busy}
            error={errorOf("places")}
            errorId={errorId("places")}
            needs={check.valid()?.needs ?? []}
            onChange={(places) => { setForm("places", places); }}
          />

          <span class={PC_LBL}>{pst("edit.setup")}<small>{pst("edit.setup.hint")}</small></span>
          <PreparedSetup
            form={form}
            options={props.options}
            disabled={props.busy}
            errorOf={errorOf}
            errorId={errorId}
            onChange={(field, v) => { if (field === "provider") setForm(withProvider(unwrap(form), v, props.options)); else setForm(field, v); }}
          />
        </div>

        <div class={PC_SPLIT}>
          <div class={PC_COLUMN}>
            <PreparedPrompt
              id={idOf("prompt")}
              value={form.prompt}
              mode={mode()}
              error={errorOf("prompt")}
              check={check.state()}
              shared={shared()}
              inputs={form.inputs}
              envAllowed={ownPreset()}
              env={env()}
              disabled={props.busy}
              onInput={(v) => { setForm("prompt", v); }}
              onRetry={check.retry}
            />
          </div>
          <PreparedInputs
            inputs={form.inputs}
            errors={inputErrors()}
            disabled={props.busy}
            onChange={(inputs) => { setForm("inputs", reconcile(inputs, { key: "key" })); }}
          />
        </div>

        <div class={PC_FOOT}>
          <Button tone="primary" disabled={!ready()} aria-describedby={ready() ? undefined : idOf("off")} data-action="preset-save" onPress={save}>
            {props.busy ? pst("edit.saving") : pst("edit.save")}
          </Button>
          <Button emphasis="low" icon="play" disabled={!ready()} title={pst("edit.test.title")} aria-describedby={ready() ? undefined : idOf("off")} data-action="preset-test" onPress={testStart}>
            {pst("edit.test")}
          </Button>
          <Button emphasis="low" disabled={props.busy} data-action="preset-cancel" onPress={() => { leave(); }}>{pst("edit.cancel")}</Button>
          <span class={PC_SPACER} />
          <Show when={!ownPreset() && props.preset?.edited === true}>
            <Button emphasis="low" disabled={props.busy} data-action="preset-reset-default" onPress={props.onReset}>
              {pst("edit.reset", { plugin: props.pluginName ?? plugin() })}
            </Button>
          </Show>
        </div>
        <Show when={!ready() && !props.busy}><p class={PC_NOTE} id={idOf("off")}>{pst("edit.off")}</p></Show>
        <Show when={props.error}>{(m) => <><p class={PC_ERR} role="alert" data-save-error="">{pst("busy.error", { message: m() })}</p><InvestigateError surface="settings" area="Prepared conversations: editor" message={pst("busy.error", { message: m() })} /></>}</Show>
      </section>
      <Confirm
        open={discarding() !== null}
        tone="danger"
        title={pst("discard.title")}
        text={pst("discard.text", { title: title() })}
        confirmLabel={pst("discard.do")}
        cancelLabel={pst("discard.keep")}
        data-node="preset-discard"
        onConfirm={() => { const then = discarding(); setDiscarding(null); then?.(); }}
        onClose={() => { setDiscarding(null); }}
      />
      <Confirm
        open={secrets() !== null}
        title={pst("secret.title", { names: listText(secrets() ?? []) })}
        text={pstCount("secret.text", secrets()?.length ?? 0, { names: listText(secrets() ?? []) })}
        confirmLabel={pst("secret.do")}
        cancelLabel={pst("secret.keep")}
        data-node="preset-secret"
        onConfirm={() => { setSecrets(null); props.onSave(snapshot()); }}
        onClose={() => { setSecrets(null); }}
      />
    </div>
  );
}
