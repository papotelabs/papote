// Add a source, under the list of Settings › Marketplace › Advanced › Sources (wiki: Updates and
// distribution › Sources and the remote catalogue, step 13; mockup settings-marketplace's
// `#src-add` and, for a local folder, `#src-add-local`). A repository's root is read with
// `plugin.sourceProbe` as soon as the address is left, a folder chosen or a root file picked;
// its fingerprint is shown to check, its suggested name fills an untouched Name, and a root that
// grants a badge (the Papote catalogue's, D13) locks the badge field. Add sends `plugin.sourceAdd`
// without `confirmBadge`; a badge, typed or granted, comes back `badge-needs-confirmation` and
// the confirmation's Trust and add sends it again with it. A local folder has no root and no
// badge (D17): it is added as it is. The new row comes with `plugin.sourcesChanged`.
//
// Departures from the mockup: Kind stays first for a local folder too (the mockup puts the folder
// first there), so changing it does not move the fields under the person; a URL kind has no
// "Choose a folder…" (its address is an https URL: the server refuses a folder for it), and the
// folder kinds' button is the shared path field's "Browse…"; the root choices are the library's
// framed radios.

import type { SourceView } from "@bindings/SourceView";
import { Show, batch, createMemo, createSignal, onMount } from "solid-js";
import { createStore } from "solid-js/store";
import { remoteOn } from "../../state/experimental";
import { sourcesState } from "../../state/pluginSources";
import { shellBrowser } from "../../state/fs";
import { HOST_OS } from "../../state/unusable";
import { folderPlaceholder } from "../../state/workspaceFolder";
import {
  type AddField,
  type AddForm,
  type Probe,
  type RootFrom,
  addBlocked,
  addKindsFor,
  addParams,
  firstAddKind,
  addressIsFolder,
  addressProblem,
  folderName,
  hasRoot,
  isAddKind,
  nameAfterSuggestion,
  needsProbe,
  probeFor,
  probeKeyOf,
  sameProbeKey,
} from "../../state/sourceAdd";
import { addSource, probeSource } from "../../state/sourceAddCalls";
import { MAX_SOURCE_BADGE, MAX_SOURCE_NAME, PAPOTE_BADGE, badgeProblem, labelProblem, shortFingerprint } from "../../state/sourceEdit";
import { sx } from "../../state/sourceStrings";
import { Button, PathField, Select, TextField } from "../lib";
import { BADGE_NON } from "./look";
import {
  ADD_ADDR,
  ADD_CONFIRM,
  ADD_ERR,
  ADD_FIT,
  ADD_FOOT,
  ADD_FORM,
  ADD_GRID,
  ADD_HINT,
  ADD_INLINE,
  ADD_LINK,
  BADGE_ACCENT,
  BADGE_CUSTOM,
  MK_FP,
} from "./marketLook";
import { FingerprintBox, RootChoice, pickRootFile } from "./SourceAddRoot";
import { WithPart } from "./WithPart";

const CHANNELS = [
  { value: "stable", label: sx("channel.stable") },
  { value: "beta", label: sx("channel.beta") },
];

/** What the server refused, by where it is shown; edited away field by field. */
type Refused = Partial<Record<AddField | "form", string>>;

export function SourceAddForm(props: { onClose: () => void; onAdded: (view: SourceView) => void }) {
  const [form, setForm] = createStore<AddForm>({
    kind: firstAddKind(remoteOn()), address: "", rootFrom: "fetch", rootFile: null, name: "", badge: "", channel: "stable",
  });
  const [nameTouched, setNameTouched] = createSignal(false);
  const [addressLeft, setAddressLeft] = createSignal(false);
  const [probe, setProbe] = createSignal<Probe>({ status: "idle" });
  const [refused, setRefused] = createStore<Refused>({});
  const [fileError, setFileError] = createSignal<string | null>(null);
  const [rootChanged, setRootChanged] = createSignal(false);
  const [confirming, setConfirming] = createSignal<string | null>(null);
  const [adding, setAdding] = createSignal(false);
  // The folder last committed, the path field's value: giving it each keystroke would reset what is typed.
  const [folder, setFolder] = createSignal("");
  let kindSelect: HTMLSelectElement | undefined;
  let addButton: HTMLButtonElement | undefined;
  let notNow: HTMLButtonElement | undefined;
  onMount(() => { kindSelect?.focus(); });

  const key = createMemo(() => probeKeyOf(form), undefined, { equals: sameProbeKey });
  const current = createMemo(() => probeFor(probe(), key()));
  const probed = () => { const p = current(); return p.status === "read" ? p.result : null; };
  const granted = () => probed()?.badge ?? null;
  const local = () => !hasRoot(form.kind);
  const addressError = () => refused.address ?? (addressLeft() ? addressProblem(form.kind, form.address) : null);
  const nameError = () => refused.name ?? (nameTouched() ? labelProblem(form.name, MAX_SOURCE_NAME) : null);
  const badgeError = () => (local() || granted() !== null ? null : refused.badge ?? badgeProblem(form.badge));
  // A refused field keeps Add off until it is edited, as Edit…'s Save.
  const blocked = () => (refused.address ?? refused.name ?? refused.badge) !== undefined ? sx("add.fixFirst") : addBlocked(form, probed());

  /** Forgets what the server said about the form as it was. */
  const edited = (field?: AddField) => {
    batch(() => {
      if (field !== undefined) setRefused(field, undefined);
      setRefused("form", undefined);
      setConfirming(null);
      setRootChanged(false);
    });
  };

  /** Reads the root for the form as it is now, unless it is read or under way; `again` reads it anyway. */
  const readRoot = async (again = false) => {
    const k = key();
    if (k === null || (!again && !needsProbe(probe(), k))) return;
    setProbe({ status: "reading", key: k });
    const outcome = await probeSource(k);
    // An answer for a form since changed is dropped.
    if (!sameProbeKey(k, key())) return;
    if (outcome.kind === "failed") {
      setProbe({ status: "failed", key: k, text: outcome.text });
      return;
    }
    batch(() => {
      setProbe({ status: "read", key: k, result: outcome.result });
      setForm("name", (n) => nameAfterSuggestion(n, nameTouched(), outcome.result.suggestedName));
    });
  };

  const setKind = (value: string) => {
    if (!isAddKind(value) || value === form.kind || !addKindsFor(remoteOn()).includes(value)) return;
    const wasFolder = addressIsFolder(form.kind);
    batch(() => {
      setForm("kind", value);
      // A URL does not do for a folder kind, nor a folder for a URL kind.
      if (wasFolder !== addressIsFolder(value)) {
        setForm("address", "");
        setFolder("");
        setAddressLeft(false);
      }
      setRefused({ address: undefined, badge: undefined });
      edited();
    });
    if (value === "local-folder") suggestFolderName();
    void readRoot();
  };
  const typeAddress = (value: string) => {
    setForm("address", value);
    edited("address");
  };
  const leaveAddress = () => {
    setAddressLeft(true);
    if (local()) suggestFolderName();
    void readRoot();
  };
  const chooseFolder = (path: string) => {
    setFolder(path);
    typeAddress(path);
    leaveAddress();
  };
  const suggestFolderName = () => {
    const suggested = folderName(form.address);
    setForm("name", (n) => nameAfterSuggestion(n, nameTouched(), suggested === "" ? null : suggested));
  };
  const setRootFrom = (from: RootFrom) => {
    setForm("rootFrom", from);
    edited();
    void readRoot();
  };
  const chooseRootFile = async () => {
    const pick = await pickRootFile();
    if (pick.kind === "none") return;
    if (pick.kind === "error") {
      setFileError(pick.text);
      return;
    }
    batch(() => {
      setFileError(null);
      setForm({ rootFile: pick.file, rootFrom: "file" });
      edited();
    });
    void readRoot();
  };

  const add = async (confirm: boolean) => {
    setAddressLeft(true);
    setNameTouched(true);
    if (adding() || blocked() !== null) return;
    const params = addParams(form, probed(), confirm);
    setAdding(true);
    setRefused("form", undefined);
    const outcome = await addSource(params, (id) => sourcesState.sources.find((s) => s.id === id)?.name ?? id);
    setAdding(false);
    if (outcome.kind === "added") {
      props.onAdded(outcome.view);
      return;
    }
    if (outcome.kind === "failed") {
      setRefused("form", outcome.text);
      return;
    }
    const placed = outcome.placed;
    if (placed.at === "confirm") {
      setConfirming(placed.badge);
      notNow?.focus();
    } else if (placed.at === "root-changed") {
      setConfirming(null);
      await readRoot(true);
      setRootChanged(true);
    } else {
      setConfirming(null);
      setRefused(placed.at, placed.text);
    }
  };
  const notYet = () => {
    setConfirming(null);
    addButton?.focus();
  };
  const idleText = () => {
    if (form.rootFrom === "file" && form.rootFile === null) return sx("add.fpIdleFile");
    return addressIsFolder(form.kind) ? sx("add.fpIdleFolder") : sx("add.fpIdleUrl");
  };
  const addressHint = () => {
    if (form.kind === "local-folder") return sx("add.localHint");
    return addressIsFolder(form.kind) ? sx("add.folderHint") : sx("add.urlHint");
  };
  const submitText = () => {
    if (adding()) return sx("add.adding");
    return local() ? sx("add.submitFolder") : sx("add.submit");
  };

  return (
    <form
      class={ADD_FORM}
      id="src-add"
      aria-labelledby="add-h"
      data-form="source-add"
      data-kind={form.kind}
      onSubmit={(e) => { e.preventDefault(); void add(false); }}
    >
      <h3 id="add-h">{sx("add.title")}</h3>
      <div class={ADD_GRID}>
        <label for="add-kind">{sx("add.kind")}</label>
        <Select
          ref={(el: HTMLSelectElement) => { kindSelect = el; }}
          id="add-kind"
          class={ADD_FIT}
          value={form.kind}
          options={addKindsFor(remoteOn()).map((k) => ({ value: k, label: sx(`add.kind.${k}`) }))}
          disabled={adding()}
          data-field="source-kind"
          onChange={setKind}
        />
        <Show when={!local()}>
          <span aria-hidden="true" />
          <span class={ADD_HINT}>
            <WithPart text={sx("add.kindHint")} key="badge" part={<span class={BADGE_ACCENT}>{PAPOTE_BADGE}</span>} />
          </span>
        </Show>

        {/* The path field labels its own input (hidden): a second label would say it twice. */}
        <Show when={addressIsFolder(form.kind)} fallback={<label for="add-addr">{sx("add.address")}</label>}>
          <span class="text-muted" aria-hidden="true">{sx("add.address")}</span>
        </Show>
        <Show
          when={addressIsFolder(form.kind)}
          fallback={
            <TextField
              id="add-addr"
              class="font-mono"
              type="url"
              value={form.address}
              placeholder={sx("add.urlPlaceholder")}
              spellcheck={false}
              autocomplete="off"
              disabled={adding()}
              aria-invalid={addressError() !== null ? "true" : undefined}
              aria-describedby={addressError() !== null ? "add-addr-err add-addr-h" : "add-addr-h"}
              data-field="source-address"
              onInput={(v) => { typeAddress(v); }}
              onBlur={leaveAddress}
              onSubmit={leaveAddress}
            />
          }
        >
          <PathField
            id="add-addr"
            class={ADD_ADDR}
            label={sx("add.address")}
            labelHidden
            mode="folder"
            browser={shellBrowser()}
            value={folder()}
            placeholder={folderPlaceholder(HOST_OS)}
            disabled={adding()}
            error={refused.address ?? null}
            aria-describedby="add-addr-h"
            data-field="source-address"
            onInput={(v) => { typeAddress(v); }}
            onChange={(pick) => { if (pick.kind !== null) chooseFolder(pick.path); }}
          />
        </Show>
        <Show when={!addressIsFolder(form.kind) ? addressError() : null}>
          {(text) => (
            <>
              <span aria-hidden="true" />
              <span class={ADD_ERR} id="add-addr-err" role="alert" data-error="address">{text()}</span>
            </>
          )}
        </Show>
        <span aria-hidden="true" />
        <span class={ADD_HINT} id="add-addr-h">
          {addressHint()}
        </span>

        <Show when={!local()}>
          <RootChoice
            from={form.rootFrom}
            file={form.rootFile}
            error={fileError()}
            disabled={adding()}
            onFrom={setRootFrom}
            onChoose={() => void chooseRootFile()}
          />
          <FingerprintBox
            probe={current()}
            idle={idleText()}
            fileName={form.rootFrom === "file" ? form.rootFile?.name ?? null : null}
            folder={addressIsFolder(form.kind)}
            changed={rootChanged()}
            onRetry={() => void readRoot(true)}
          />
        </Show>

        <label for="add-name">{sx("add.name")}</label>
        <TextField
          id="add-name"
          value={form.name}
          maxlength={MAX_SOURCE_NAME}
          disabled={adding()}
          aria-invalid={nameError() !== null ? "true" : undefined}
          aria-describedby={nameError() !== null ? "add-name-err" : undefined}
          data-field="source-name"
          onInput={(v) => { setNameTouched(true); setForm("name", v); edited("name"); }}
        />
        <Show when={nameError()}>
          {(text) => (
            <>
              <span aria-hidden="true" />
              <span class={ADD_ERR} id="add-name-err" role="alert" data-error="name">{text()}</span>
            </>
          )}
        </Show>

        <Show
          when={!local()}
          fallback={
            <>
              <span class="text-muted">{sx("add.trust")}</span>
              <span class="text-xs" data-part="local-trust">
                <WithPart text={sx("add.localTrust")} key="badge" part={<span class={BADGE_NON}>{sx("trust.localBadge")}</span>} />
              </span>
            </>
          }
        >
          <label for="add-badge">{sx("edit.badge")}</label>
          <Show
            when={granted()}
            fallback={
              <div class={ADD_INLINE}>
                <TextField
                  id="add-badge"
                  value={form.badge}
                  placeholder={sx("edit.badgeNone")}
                  maxlength={MAX_SOURCE_BADGE}
                  disabled={adding()}
                  aria-invalid={badgeError() !== null ? "true" : undefined}
                  aria-describedby={badgeError() !== null ? "add-badge-err add-badge-h" : "add-badge-h"}
                  data-field="source-badge"
                  onInput={(v) => { setForm("badge", v); edited("badge"); }}
                />
                <Show when={form.badge.trim() !== "" && badgeError() === null}>
                  <span class={ADD_HINT} data-part="badge-preview">
                    {sx("edit.shownAs")} <span class={BADGE_CUSTOM}>{form.badge.trim()}</span>
                  </span>
                </Show>
              </div>
            }
          >
            {(badge) => (
              <span class="flex flex-wrap items-center gap-2" data-part="badge-locked">
                <span class={BADGE_ACCENT}>{badge()}</span>
                <span class={ADD_HINT}>{sx("add.badgeLocked")}</span>
              </span>
            )}
          </Show>
          <Show when={badgeError()}>
            {(text) => (
              <>
                <span aria-hidden="true" />
                <span class={ADD_ERR} id="add-badge-err" role="alert" data-error="badge">{text()}</span>
              </>
            )}
          </Show>
          <Show when={granted() === null}>
            <span aria-hidden="true" />
            <span class={ADD_HINT} id="add-badge-h">{sx("add.badgeHint")}</span>
          </Show>

          <label for="add-chan">{sx("add.channel")}</label>
          <Select
            id="add-chan"
            class={ADD_FIT}
            value={form.channel}
            options={CHANNELS}
            disabled={adding()}
            data-field="source-channel"
            onChange={(v) => { if (v === "stable" || v === "beta") setForm("channel", v); }}
          />
        </Show>
      </div>

      <Show when={local()}>
        <p class={`m-0 ${ADD_HINT}`}>{sx("add.localNote")}</p>
      </Show>

      <Show when={confirming()}>
        {(shown) => (
          <div class={ADD_CONFIRM} id="src-confirm" role="alertdialog" aria-labelledby="src-confirm-h" aria-describedby="src-confirm-d" data-part="badge-confirm">
            <span>
              <b id="src-confirm-h">
                <WithPart text={sx("edit.confirm")} key="badge" part={<span class={shown() === PAPOTE_BADGE ? BADGE_ACCENT : BADGE_CUSTOM}>{shown()}</span>} />
              </b>{" "}
              <span id="src-confirm-d">
                {sx("edit.confirmMore")}{" "}
                <Show when={probed()?.fingerprint} fallback={sx("edit.confirmNoRoot")}>
                  {(fp) => <WithPart text={sx("edit.confirmRoot")} key="fingerprint" part={<span class={MK_FP}>{shortFingerprint(fp())}</span>} />}
                </Show>
              </span>
            </span>
            <div class="flex flex-wrap gap-2">
              <Button ref={(el: HTMLButtonElement) => { notNow = el; }} disabled={adding()} data-action="badge-not-now" onPress={notYet}>
                {sx("edit.notNow")}
              </Button>
              <Button tone="primary" disabled={adding()} data-action="badge-trust" onPress={() => void add(true)}>
                {sx("add.trustAdd")}
              </Button>
            </div>
          </div>
        )}
      </Show>

      <Show when={refused.form}>
        {(text) => <p class={`m-0 ${ADD_ERR}`} role="alert" data-error="form">{text()}</p>}
      </Show>

      <div class={ADD_FOOT}>
        <Show when={local() && remoteOn()}>
          <Button class={ADD_LINK} data-action="source-other-kinds" onPress={() => { setKind("company-copy"); kindSelect?.focus(); }}>
            {sx("add.otherKinds")}
          </Button>
        </Show>
        <span class="flex-1" />
        <Button size="large" emphasis="low" disabled={adding()} data-action="source-add-cancel" onPress={() => { props.onClose(); }}>
          {sx("add.cancel")}
        </Button>
        <Button
          ref={(el: HTMLButtonElement) => { addButton = el; }}
          type="submit"
          size="large"
          tone="primary"
          disabled={adding() || blocked() !== null}
          title={blocked() ?? undefined}
          aria-busy={adding() ? "true" : undefined}
          data-action="source-add-submit"
        >
          {submitText()}
        </Button>
      </div>
    </form>
  );
}
