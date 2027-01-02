// "Edit <source>": a saved source's name and origin badge, through `plugin.sourceUpdate` (wiki:
// Updates and distribution › Sources and the remote catalogue, D16, step 5b; mockup
// settings-marketplace's `#se-acme`, `#se-opr`, `#se-oct`, `#se-mine`). A new badge is confirmed
// first: Save sends the change without `confirmBadge`, the server checks the name and badge and
// answers `badge-needs-confirmation` last, and the confirmation's Trust and save sends it again
// with it. A root the catalogue's keeps "Papote" and a local folder "local": their badge is shown
// locked, never sent. A refusal is shown under its field, and Save stays off until it is edited.
// What is typed is kept for that source until saved or closed (sourceAddKept.ts), and the dialog
// comes back open with it (MarketplaceAdvanced.tsx).
//
// Departure from the mockup: the dialog's close button reads "Close" (the library's), not "Cancel".

import type { SourceView } from "@bindings/SourceView";
import { Show, createEffect, createMemo, createSignal, on, untrack } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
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
  elidedFingerprint,
} from "../../state/sourceEdit";
import { sx } from "../../state/sourceStrings";
import { Button, Dialog, DialogFooter, Glyph, TextField } from "../lib";
import { BadgeConfirm, BadgeInput, FieldError } from "./SourceBadgeParts";
import { sourceEditDraft } from "./sourceAddKept";
import { BADGE_NON } from "./look";
import { WithPart } from "./WithPart";
import { ADD_ERR, BADGE_ACCENT, EDIT_FIXED, EDIT_GRID, MK_FP, MK_NOBADGE } from "./marketLook";

/** What the server refused, by where it is shown; edited away field by field. */
interface Refused {
  name?: string;
  badge?: string;
  form?: string;
}

export function SourceEditDialog(props: { view: SourceView; onClose: () => void }) {
  // The fields start from what was typed for this source and kept, else the source as it was when the dialog opened.
  const kept = untrack(() => sourceEditDraft.get("source") === props.view.id);
  const [name, setName] = createSignal(untrack(() => (kept ? sourceEditDraft.get("name") : props.view.name)));
  const [badge, setBadge] = createSignal(untrack(() => (kept ? sourceEditDraft.get("badge") : props.view.badge ?? "")));
  // Kept as typed, for this source; the draft goes when nothing differs from the source, and on close.
  createEffect(on([name, badge], ([n, b]) => {
    if (n === props.view.name && b === (props.view.badge ?? "")) { sourceEditDraft.clear(); return; }
    sourceEditDraft.set("source", props.view.id); sourceEditDraft.set("name", n); sourceEditDraft.set("badge", b);
  }, { defer: true }));
  /** Closes the dialog, saved or cancelled: its draft goes. */
  const done = () => { sourceEditDraft.clear(); props.onClose(); };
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

  const close = () => { if (!saving()) done(); };
  const edited = (field: "name" | "badge", value: string) => {
    (field === "name" ? setName : setBadge)(value);
    setRefused({ [field]: undefined, form: undefined });
    setConfirming(null);
  };
  const save = async (confirm: boolean) => {
    if (saving() || blocked()) return;
    const edit = editOf(props.view, name(), badge(), lock());
    if (isNoChange(edit)) {
      done();
      return;
    }
    setSaving(true);
    setRefused({ form: undefined });
    const outcome = await editSource(props.view, edit, confirm);
    setSaving(false);
    if (outcome.kind === "saved") {
      done();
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
        <FieldError id="src-edit-name" field="name" text={nameError()} />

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
                      part={<span class={MK_FP}>{elidedFingerprint(props.view.rootFingerprint ?? "", 1)}</span>}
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
          <BadgeConfirm
            id="src-edit-confirm"
            badge={shown()}
            fingerprint={props.view.rootFingerprint}
            busy={saving()}
            trust={sx("edit.trust")}
            notNowRef={(el) => { notNow = el; }}
            onNotNow={notYet}
            onTrust={() => void save(true)}
          />
        )}
      </Show>

      <Show when={refused.form}>
        {(text) => <><p class={`m-0 ${ADD_ERR}`} role="alert" data-error="form">{text()}</p><InvestigateError surface="settings" area="Marketplace sources: edit a source" message={text()} /></>}
      </Show>

      <DialogFooter>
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
      </DialogFooter>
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
  return (
    <>
      <label for="src-edit-badge">{sx("edit.badge")}</label>
      <BadgeInput id="src-edit-badge" value={props.badge} error={props.error} hintId="src-edit-badge-h" onInput={props.onInput} onSubmit={props.onSubmit} />
      <FieldError id="src-edit-badge" field="badge" text={props.error} />
      <span aria-hidden="true" />
      <span class="text-xs text-muted" id="src-edit-badge-h">
        <Show
          when={props.badge.trim() === ""}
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
