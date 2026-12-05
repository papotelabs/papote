// "Edit <source>": a saved source's name and origin badge, through `plugin.sourceUpdate` (wiki:
// Updates and distribution › Sources and the remote catalogue, D16, step 5b; mockup
// settings-marketplace's `#se-acme`, `#se-opr`, `#se-oct`, `#se-mine`). A new badge is confirmed
// first: Save sends the change without `confirmBadge`, the server checks the name and badge and
// answers `badge-needs-confirmation` last, and the confirmation's Trust and save sends it again
// with it. A root the catalogue's keeps "Papote" and a local folder "local": their badge is shown
// locked, never sent. A refusal is shown under its field, and Save stays off until it is edited.
//
// Departure from the mockup: the dialog's close button reads "Close" (the library's), not "Cancel".

import type { SourceView } from "@bindings/SourceView";
import { Show, createMemo, createSignal, untrack } from "solid-js";
import { createStore } from "solid-js/store";
import { editSource, sourcesState } from "../../state/pluginSources";
import {
  MAX_SOURCE_BADGE,
  MAX_SOURCE_NAME,
  PAPOTE_BADGE,
  badgeLock,
  badgeProblem,
  editOf,
  isNoChange,
  labelProblem,
  shortFingerprint,
} from "../../state/sourceEdit";
import { sx } from "../../state/sourceStrings";
import { Button, Dialog, Glyph, TextField } from "../lib";
import { BADGE_NON } from "./look";
import { WithPart } from "./WithPart";
import { BADGE_ACCENT, BADGE_CUSTOM, MK_FP, MK_NOBADGE } from "./marketLook";

/** The mockup's `.mk-edit .mk-grid`: labels in a 7rem column, one column on a phone. */
const EDIT_GRID = "grid grid-cols-[7rem_minmax(0,1fr)] items-center gap-x-3 gap-y-2 text-sm max-regular:grid-cols-[minmax(0,1fr)] [&>label]:text-muted";
/** `.mk-inline`: the badge field and its preview. */
const EDIT_INLINE = "flex flex-wrap items-center gap-2 [&>.ui-text-field]:min-inline-0 [&>.ui-text-field]:flex-[1_1_14rem]";
/** `.mk-fixed`: a badge that cannot change, its lock and why. */
const EDIT_FIXED = "flex flex-wrap items-center gap-2 text-sm";
/** `.mk-ferr`: a field's refusal. */
const FIELD_ERR = "text-xs text-bad-text";
/** `.mk-confirm`: the new badge's confirmation, in the pending colours. */
const CONFIRM = "flex flex-col gap-2 rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-xs text-pending-text";

/** What the server refused, by where it is shown; edited away field by field. */
interface Refused {
  name?: string;
  badge?: string;
  form?: string;
}

export function SourceEditDialog(props: { view: SourceView; onClose: () => void }) {
  // The fields start from the source as it was when the dialog opened.
  const [name, setName] = createSignal(untrack(() => props.view.name));
  const [badge, setBadge] = createSignal(untrack(() => props.view.badge ?? ""));
  const [refused, setRefused] = createStore<Refused>({});
  const [confirming, setConfirming] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  const lock = createMemo(() => badgeLock(props.view, sourcesState.sources));
  const nameError = () => refused.name ?? labelProblem(name(), MAX_SOURCE_NAME);
  const badgeError = () => (lock() === null ? refused.badge ?? badgeProblem(badge()) : null);
  const blocked = () => nameError() !== null || badgeError() !== null;
  const fixFirstTitle = () => {
    if (nameError() !== null) return sx("edit.fixFirst");
    return badgeError() !== null ? sx("edit.fixBadgeFirst") : undefined;
  };
  let saveButton: HTMLButtonElement | undefined;
  let notNow: HTMLButtonElement | undefined;

  const close = () => { if (!saving()) props.onClose(); };
  const edited = (field: "name" | "badge", value: string) => {
    (field === "name" ? setName : setBadge)(value);
    setRefused({ [field]: undefined, form: undefined });
    setConfirming(null);
  };
  const save = async (confirm: boolean) => {
    if (saving() || blocked()) return;
    const edit = editOf(props.view, name(), badge(), lock());
    if (isNoChange(edit)) {
      props.onClose();
      return;
    }
    setSaving(true);
    setRefused({ form: undefined });
    const outcome = await editSource(props.view, edit, confirm);
    setSaving(false);
    if (outcome.kind === "saved") {
      props.onClose();
    } else if (outcome.kind === "failed") {
      setRefused("form", sx("edit.failed", { message: outcome.message }));
    } else if (outcome.placed.at === "confirm") {
      setConfirming(outcome.placed.badge);
      notNow?.focus();
    } else {
      setConfirming(null);
      setRefused(outcome.placed.at, outcome.placed.text);
    }
  };
  const notYet = () => {
    setConfirming(null);
    saveButton?.focus();
  };

  return (
    <Dialog
      open
      title={sx("edit.title", { name: props.view.name })}
      data-dialog="source-edit"
      data-source={props.view.id}
      onClose={close}
    >
      <div class={EDIT_GRID}>
        <label for="src-edit-name">{sx("edit.name")}</label>
        <TextField
          id="src-edit-name"
          autofocus
          value={name()}
          maxlength={MAX_SOURCE_NAME}
          aria-invalid={nameError() !== null ? "true" : undefined}
          aria-describedby={nameError() !== null ? "src-edit-name-err" : undefined}
          data-field="source-name"
          onInput={(v) => { edited("name", v); }}
          onSubmit={() => void save(false)}
        />
        <Show when={nameError()}>
          {(text) => (
            <>
              <span aria-hidden="true" />
              <span class={FIELD_ERR} id="src-edit-name-err" role="alert" data-error="name">{text()}</span>
            </>
          )}
        </Show>

        <Show when={lock()} fallback={<BadgeField name={name()} badge={badge()} error={badgeError()} onInput={(v) => { edited("badge", v); }} onSubmit={() => void save(false)} />}>
          {(locked) => (
            <>
              <span class="text-muted">{sx("edit.badge")}</span>
              <span class={EDIT_FIXED} data-part="badge-locked" data-lock={locked()}>
                <Show when={locked() === "papote"} fallback={<span class={BADGE_NON}>{sx("trust.localBadge")}</span>}>
                  <span class={BADGE_ACCENT}>{PAPOTE_BADGE}</span>
                </Show>
                <Glyph name="lock" />
                <span class="text-xs text-muted">
                  <Show when={locked() === "papote"} fallback={sx("edit.lockLocal")}>
                    <WithPart
                      text={sx("edit.lockPapote")}
                      key="fingerprint"
                      part={<span class={MK_FP}>{shortFingerprint(props.view.rootFingerprint ?? "", 1)}</span>}
                    />
                  </Show>
                </span>
              </span>
            </>
          )}
        </Show>
      </div>

      <Show when={confirming()}>
        {(shown) => (
          <div class={CONFIRM} role="alertdialog" aria-labelledby="src-edit-confirm-h" aria-describedby="src-edit-confirm-d" data-part="badge-confirm">
            <span>
              <b id="src-edit-confirm-h">
                <WithPart text={sx("edit.confirm")} key="badge" part={<span class={BADGE_CUSTOM}>{shown()}</span>} />
              </b>{" "}
              <span id="src-edit-confirm-d">
                {sx("edit.confirmMore")}{" "}
                <Show when={props.view.rootFingerprint} fallback={sx("edit.confirmNoRoot")}>
                  {(fp) => <WithPart text={sx("edit.confirmRoot")} key="fingerprint" part={<span class={MK_FP}>{shortFingerprint(fp())}</span>} />}
                </Show>
              </span>
            </span>
            <div class="flex flex-wrap gap-2">
              <Button ref={(el: HTMLButtonElement) => { notNow = el; }} disabled={saving()} data-action="badge-not-now" onPress={notYet}>
                {sx("edit.notNow")}
              </Button>
              <Button tone="primary" disabled={saving()} data-action="badge-trust" onPress={() => void save(true)}>
                {sx("edit.trust")}
              </Button>
            </div>
          </div>
        )}
      </Show>

      <Show when={refused.form}>
        {(text) => <p class={`m-0 ${FIELD_ERR}`} role="alert" data-error="form">{text()}</p>}
      </Show>

      <div class="flex flex-wrap items-center gap-2">
        <span class="flex-1" />
        <Button size="large" emphasis="low" disabled={saving()} data-action="source-edit-cancel" onPress={close}>{sx("edit.cancel")}</Button>
        <Button
          ref={(el: HTMLButtonElement) => { saveButton = el; }}
          size="large"
          tone="primary"
          disabled={saving() || blocked()}
          title={fixFirstTitle()}
          aria-busy={saving() ? "true" : undefined}
          data-action="source-edit-save"
          onPress={() => void save(false)}
        >
          {saving() ? sx("edit.saving") : sx("edit.save")}
        </Button>
      </div>
    </Dialog>
  );
}

/** The badge's field, its preview, and the hint: what none means, or the rules for one. */
function BadgeField(props: {
  name: string;
  badge: string;
  error: string | null;
  onInput: (value: string) => void;
  onSubmit: () => void;
}) {
  const shown = () => props.badge.trim();
  return (
    <>
      <label for="src-edit-badge">{sx("edit.badge")}</label>
      <div class={EDIT_INLINE}>
        <TextField
          id="src-edit-badge"
          value={props.badge}
          placeholder={sx("edit.badgeNone")}
          maxlength={MAX_SOURCE_BADGE}
          aria-invalid={props.error !== null ? "true" : undefined}
          aria-describedby={props.error !== null ? "src-edit-badge-err src-edit-badge-h" : "src-edit-badge-h"}
          data-field="source-badge"
          onInput={(v) => { props.onInput(v); }}
          onSubmit={() => { props.onSubmit(); }}
        />
        <Show when={shown() !== "" && props.error === null}>
          <span class="text-xs text-muted" data-part="badge-preview">
            {sx("edit.shownAs")} <span class={BADGE_CUSTOM}>{shown()}</span>
          </span>
        </Show>
      </div>
      <Show when={props.error}>
        {(text) => (
          <>
            <span aria-hidden="true" />
            <span class={FIELD_ERR} id="src-edit-badge-err" role="alert" data-error="badge">{text()}</span>
          </>
        )}
      </Show>
      <span aria-hidden="true" />
      <span class="text-xs text-muted" id="src-edit-badge-h">
        <Show
          when={shown() === ""}
          fallback={sx("edit.badgeHint", { max: MAX_SOURCE_BADGE })}
        >
          <WithPart
            text={sx("edit.noBadgeHint", { max: MAX_SOURCE_BADGE })}
            key="name"
            part={<span class={`${MK_NOBADGE} p-0`}>{props.name.trim()}</span>}
          />
        </Show>
      </span>
    </>
  );
}
