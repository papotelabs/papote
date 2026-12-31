// The editor of one preset (wiki: Prepared conversations › Settings › Prepared conversations; mockup
// generic/prepared-conversations-edit.html): its name, icon, place (the person's own only: a
// plugin's keeps its manifest's), setup (agent, provider, model, effort, each "Default" when not
// set, from the workspace's `ChoiceOptions`) and prompt, checked live, each error under its field. Save sends one `prepared.set` edit, or with faults moves to the first one; Reset
// to the plugin's default is `prepared.reset` of a plugin's preset the person changed. Saving goes
// back to the list; so do Cancel, Escape and the frame's crumb (useSubPlace), asking first when
// something was changed.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { Workspace } from "@bindings/Workspace";
import { For, Show, createMemo, createSignal, createUniqueId, onMount, untrack } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { createStore, unwrap } from "solid-js/store";
import { EFFORTS, effortLabel, modelOf, providerOf } from "../../state/pame";
import { OWN, placeOfPreset } from "../../state/preparedMenu";
import {
  PRESET_ICONS, checkForm, formOf, placeLabel, withProvider, type FormField, type PlaceOption, type PresetForm,
} from "../../state/preparedSettings";
import { pst } from "../../state/preparedSettingsStrings";
import { Button, Glyph, IconButton, RadioGroup, Select, TextField, type Choice } from "../lib";
import { Confirm } from "../lib/feedback/Feedback";
import { PreparedPrompt } from "./PreparedPrompt";
import {
  PC_CARD, PC_EDIT, PC_ERR, PC_FIELD, PC_FOOT, PC_FORM, PC_ICONS, PC_ICON_BTN, PC_LBL, PC_NOTE, PC_PLUGNOTE, PC_SETUP, PC_SETUP_CELL, PC_SPACER,
} from "./preparedLook";
import { PAGE_HEAD, PAGE_TITLE } from "./look";
import { useSubPlace } from "./SettingsCrumbs";
import { NOTICE } from "../look";

/** The words of an icon choice: its name, readable. */
const iconName = (icon: string) => icon.replaceAll("-", " ");

/** The fields in the order they are drawn: Save with faults goes to the first. */
const FIELD_ORDER: readonly FormField[] = ["title", "place", "agent", "provider", "model", "prompt"];

/** Whether an Escape pressed on `target` is another part's: a select, an open menu, list box or dialog. */
function escapeTakenBy(target: EventTarget | null): boolean {
  return target instanceof Element && (target.tagName === "SELECT" || target.closest("dialog, [role=menu], [role=listbox]") !== null);
}

export function PreparedEditor(props: {
  /** The preset edited; null for a new one of the person's own. */
  preset: PreparedPreset | null;
  workspace: Workspace;
  places: readonly PlaceOption[];
  /** The plugin's name, for a plugin's preset. */
  pluginName: string | null;
  options: ChoiceOptions | null;
  optionsError: string | null;
  busy: boolean;
  /** Why the last save or reset failed. */
  error: string | null;
  onSave: (form: PresetForm) => void;
  onReset: () => void;
  onCancel: () => void;
}) {
  // A plain copy: the store's form moves with each keystroke, the opened one stays.
  const initial = untrack(() => formOf(props.preset));
  const [form, setForm] = createStore<PresetForm>({ ...initial });
  const [tried, setTried] = createSignal(false);
  const [discarding, setDiscarding] = createSignal(false);
  const uid = createUniqueId();
  const idOf = (field: string) => `pc-${field}-${uid}`;
  const errorId = (field: FormField) => idOf(`${field}-error`);
  const plugin = () => props.preset?.plugin ?? OWN;
  const ownPreset = () => plugin() === OWN;
  const place = () => props.places.find((p) => p.place === form.place);
  const errors = createMemo(() => checkForm(form, { facts: place()?.facts ?? null, options: props.options, initial }));
  /** Shown once the field was touched or Save was pressed, so a new form does not open in red. */
  const errorOf = (field: FormField) => (tried() || form[field] !== initial[field] ? errors()[field] : undefined);
  const changed = () => (Object.keys(initial) as (keyof PresetForm)[]).some((k) => form[k] !== initial[k]);

  let root: HTMLDivElement | undefined;
  let nameField: HTMLInputElement | undefined;
  onMount(() => { nameField?.focus(); });

  /** Focuses the first field at fault, scrolled to the middle so its error under it shows too. */
  const focusFirstFault = () => {
    const first = FIELD_ORDER.find((f) => errors()[f] !== undefined);
    const at = first === undefined ? null : (root?.querySelector<HTMLElement>(`[data-field="${first}"]`) ?? null);
    if (at === null) return;
    const field = at.matches("input, select, textarea") ? at : (at.querySelector<HTMLElement>("input:checked, input") ?? at);
    field.scrollIntoView({ block: "center" });
    field.focus({ preventScroll: true });
  };
  const save = () => {
    setTried(true);
    if (props.busy) return;
    if (Object.keys(errors()).length > 0) {
      focusFirstFault();
      return;
    }
    props.onSave({ ...unwrap(form) });
  };
  /** Back to the list (Escape, Cancel, the crumb), asking first when something was changed. */
  const leave = () => {
    if (changed()) setDiscarding(true);
    else props.onCancel();
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || e.defaultPrevented || e.isComposing || discarding() || escapeTakenBy(e.target)) return;
    e.preventDefault();
    leave();
  };

  const unavailable = (value: string): Choice => ({ value, label: pst("edit.unavailable", { value }) });
  const notSet = (): Choice => ({ value: "", label: pst("edit.default") });
  const agentChoices = (): Choice[] => {
    const agents = props.options?.agents ?? [];
    const out = [notSet(), ...agents.map((a) => ({ value: a.name, label: a.label }))];
    if (form.agent !== "" && !agents.some((a) => a.name === form.agent)) out.push(unavailable(form.agent));
    return out;
  };
  const providerChoices = (): Choice[] => {
    const out = [notSet(), ...(props.options?.providers ?? []).map((p) => ({ value: p.id, label: p.label }))];
    if (form.provider !== "" && providerOf(props.options, form.provider) === undefined) out.push(unavailable(form.provider));
    return out;
  };
  const modelChoices = (): Choice[] => {
    const models = providerOf(props.options, form.provider)?.models ?? [];
    const out = [notSet(), ...models.map((m) => ({ value: m.id, label: m.label }))];
    if (form.model !== "" && modelOf(props.options, form.provider, form.model) === undefined) out.push(unavailable(form.model));
    return out;
  };
  const effortChoices = (): Choice[] => [notSet(), ...EFFORTS.map((e) => ({ value: e, label: effortLabel(e) }))];
  /** A setup field's error state: set on its select, its line under it. */
  const faultOf = (field: FormField) => ({
    "aria-invalid": errorOf(field) !== undefined,
    "aria-describedby": errorOf(field) !== undefined ? errorId(field) : undefined,
  });
  const placeChoices = () => props.places.map((p) => ({
    value: p.place,
    label: p.label,
    detail: p.plugin === null ? pst("place.papote") : pst("place.from", { plugin: p.plugin }),
  }));
  /** A plugin's preset's place, in words, as the list of places names it. */
  const fixedPlace = (preset: PreparedPreset) => {
    const at = placeOfPreset(preset);
    return props.places.find((p) => p.place === at)?.label ?? placeLabel(at);
  };
  const title = () => (props.preset === null ? pst("edit.new") : props.preset.title);
  // The frame's crumb ends "Prepared conversations › <title>", its middle step this way back.
  useSubPlace(() => ({ here: title(), back: leave, action: "preset-back" }));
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
                <IconButton
                  icon={icon}
                  label={iconName(icon)}
                  class={PC_ICON_BTN}
                  aria-pressed={form.icon === icon}
                  disabled={props.busy}
                  data-icon={icon}
                  onPress={() => { setForm("icon", icon); }}
                />
              )}
            </For>
          </fieldset>

          <span class={PC_LBL} id={idOf("place")}>{pst("edit.place")}<small>{pst("edit.place.hint")}</small></span>
          <div class={PC_FIELD}>
            <Show
              when={ownPreset()}
              fallback={<p class={PC_NOTE}>{pst("edit.place.fixed", { place: props.preset ? fixedPlace(props.preset) : "" })}</p>}
            >
              <RadioGroup
                aria-labelledby={idOf("place")}
                aria-invalid={errorOf("place") !== undefined}
                aria-describedby={errorOf("place") !== undefined ? errorId("place") : undefined}
                value={form.place}
                options={placeChoices()}
                disabled={props.busy}
                data-field="place"
                onChange={(v) => { setForm("place", v); }}
              />
              {fieldError("place")}
            </Show>
          </div>

          <span class={PC_LBL}>{pst("edit.setup")}<small>{pst("edit.setup.hint")}</small></span>
          <div class={PC_FIELD}>
            <div class={PC_SETUP}>
              <div class={PC_SETUP_CELL}>
                <Select
                  label={pst("edit.agent")}
                  value={form.agent}
                  options={agentChoices()}
                  disabled={props.busy}
                  {...faultOf("agent")}
                  data-field="agent"
                  onChange={(v) => { setForm("agent", v); }}
                />
                {fieldError("agent")}
              </div>
              <div class={PC_SETUP_CELL}>
                <Select
                  label={pst("edit.provider")}
                  value={form.provider}
                  options={providerChoices()}
                  disabled={props.busy}
                  {...faultOf("provider")}
                  data-field="provider"
                  onChange={(v) => { setForm(withProvider(unwrap(form), v, props.options)); }}
                />
                {fieldError("provider")}
              </div>
              <div class={PC_SETUP_CELL}>
                <Select
                  label={pst("edit.model")}
                  value={form.model}
                  options={modelChoices()}
                  title={form.provider === "" ? pst("edit.model.noProvider") : undefined}
                  disabled={props.busy || form.provider === ""}
                  {...faultOf("model")}
                  data-field="model"
                  onChange={(v) => { setForm("model", v); }}
                />
                {fieldError("model")}
              </div>
              <Select
                label={pst("edit.effort")}
                value={form.effort}
                options={effortChoices()}
                disabled={props.busy}
                data-field="effort"
                onChange={(v) => { setForm("effort", v); }}
              />
            </div>
          </div>

          <label class={PC_LBL} for={idOf("prompt")}>{pst("edit.prompt")}<small>{pst("edit.prompt.hint")}</small></label>
          <div class={PC_FIELD}>
            <PreparedPrompt
              id={idOf("prompt")}
              value={form.prompt}
              place={place()}
              workspace={props.workspace.slug}
              plugin={plugin()}
              error={errorOf("prompt")}
              disabled={props.busy}
              onInput={(v) => { setForm("prompt", v); }}
            />
          </div>
        </div>

        <div class={PC_FOOT}>
          <Button tone="primary" disabled={props.busy} data-action="preset-save" onPress={save}>
            {props.busy ? pst("edit.saving") : pst("edit.save")}
          </Button>
          <Button emphasis="low" disabled={props.busy} data-action="preset-cancel" onPress={leave}>{pst("edit.cancel")}</Button>
          <span class={PC_SPACER} />
          <Show when={!ownPreset() && props.preset?.edited === true}>
            <Button emphasis="low" disabled={props.busy} data-action="preset-reset-default" onPress={props.onReset}>
              {pst("edit.reset", { plugin: props.pluginName ?? plugin() })}
            </Button>
          </Show>
        </div>
        <Show when={props.error}>{(m) => <><p class={PC_ERR} role="alert" data-save-error="">{pst("busy.error", { message: m() })}</p><InvestigateError surface="settings" area="Prepared conversations: editor" message={pst("busy.error", { message: m() })} /></>}</Show>
      </section>
      <Confirm
        open={discarding()}
        tone="danger"
        title={pst("discard.title")}
        text={pst("discard.text", { title: title() })}
        confirmLabel={pst("discard.do")}
        cancelLabel={pst("discard.keep")}
        data-node="preset-discard"
        onConfirm={() => { setDiscarding(false); props.onCancel(); }}
        onClose={() => { setDiscarding(false); }}
      />
    </div>
  );
}
