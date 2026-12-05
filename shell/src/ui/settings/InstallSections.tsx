// The install view's own parts (mockup marketplace-install-file): the permissions with what is new
// in this version marked and what it no longer asks for, what blocks the install, and its Details
// column (version and what it replaces, origin, the path picked, signature, updates). The
// dependencies and "What it adds" are the store page's own sections (StoreSections.tsx).

import type { InstallPlan } from "@bindings/InstallPlan";
import type { PluginDetails } from "@bindings/PluginDetails";
import { For, Show, createMemo, type JSX } from "solid-js";
import { permissionKey, permissionKeys, problemText, type Picked } from "../../state/installStrings";
import { permissionRows } from "../../state/storePage";
import { Glyph } from "../lib";
import { cx } from "../lib/native";
import { NMAIN, NMETA } from "../look";
import { BADGE_FILE, IF_NEW, IF_NOTE, IF_PATH, IF_PROBLEMS } from "./installLook";
import {
  MP_CATNOTE,
  MP_DD,
  MP_DD_MONO,
  MP_DL,
  MP_DL_ROW,
  MP_DT,
  MP_H_NOTE,
  MP_NONE,
  MP_PERM,
  MP_PERM_ICON,
  MP_PERM_LEAD,
  MP_PERMS,
  MP_SEC,
  MP_SIDE,
  MP_VAL,
  MP_VALS,
} from "./storeLook";

/** Every permission the package asks for; with a version replaced, what is new marked, and what goes listed. */
export function InstallPermissions(props: { details: PluginDetails; plan: InstallPlan }) {
  const rows = createMemo(() => permissionRows(props.details.permissions));
  const replacing = () => props.plan.replaces !== null;
  const added = createMemo(() => permissionKeys(permissionRows(props.plan.permissions.added)));
  const removed = createMemo(() => permissionRows(props.plan.permissions.removed));
  const isNew = (row: string, value: string) => replacing() && added().has(permissionKey(row, value));
  return (
    <section class={MP_SEC} aria-labelledby="if-perm-h" data-part="permissions">
      <h2 id="if-perm-h">Permissions <span class={MP_H_NOTE}>· from its plugin.json</span></h2>
      <Show when={rows().length > 0} fallback={<p class={MP_NONE}>None: it reads no file, runs no program and reaches no address.</p>}>
        <p class={MP_PERM_LEAD}><Glyph name="lock" /> Asked when you add it to a workspace; where it is added already, what is new is asked after the install.</p>
        <ul class={MP_PERMS}>
          <For each={rows()}>
            {(r) => (
              <li class={MP_PERM} data-permission={r.key}>
                <Glyph name={r.icon} class={MP_PERM_ICON} />
                <div class={NMAIN}>
                  <b>{r.title}</b>
                  <span class={cx(NMETA, MP_VALS)}>
                    <For each={r.values}>
                      {(v) => (
                        <>
                          <span class={MP_VAL}>{v}</span>
                          <Show when={isNew(r.key, v)}>
                            <span class={IF_NEW} data-new-permission="true">new in {props.plan.version}</span>
                          </Show>
                        </>
                      )}
                    </For>
                  </span>
                  <Show when={r.note}>{(n) => <span class={NMETA}>{n()}</span>}</Show>
                </div>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={replacing() && removed().length > 0}>
        <h3 class="text-sm">No longer asked for</h3>
        <ul class={MP_PERMS} data-part="permissions-removed">
          <For each={removed()}>
            {(r) => (
              <li class={MP_PERM} data-permission={r.key}>
                <Glyph name={r.icon} class={MP_PERM_ICON} />
                <div class={NMAIN}>
                  <b>{r.title}</b>
                  <span class={cx(NMETA, MP_VALS)}><For each={r.values}>{(v) => <span class={MP_VAL}>{v}</span>}</For></span>
                </div>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </section>
  );
}

/**
 * What a version replacing another can do beyond its permissions that the one replaced could not
 * (the plan's `powers`): a new agent, a changed note, a dropped confirmation, a new contribution
 * to another plugin's slot. An update that gains any is never applied by itself; this says what
 * the person confirms. Nothing for a new install, whose agents and slots the store page shows.
 */
export function InstallPowers(props: { plan: InstallPlan }) {
  const lines = createMemo(() => powerLines(props.plan));
  return (
    <Show when={props.plan.replaces !== null && lines().length > 0}>
      <section class={MP_SEC} aria-labelledby="if-powers-h" data-part="powers">
        <h2 id="if-powers-h">Also new in {props.plan.version} <span class={MP_H_NOTE}>· beyond its permissions</span></h2>
        <ul>
          <For each={lines()}>{(l) => <li class={NMETA} data-power={l.key}>{l.text}</li>}</For>
        </ul>
      </section>
    </Show>
  );
}

/** One sentence per power the plan gains. */
export function powerLines(plan: InstallPlan): { key: string; text: string }[] {
  const p = plan.powers;
  const out: { key: string; text: string }[] = [];
  if (p.agentsAdded.length > 0) out.push({ key: "agents", text: `Lends new agents to your workspaces (${p.agentsAdded.join(", ")}).` });
  if (p.noteChanged) out.push({ key: "note", text: "Changes the note it puts in every agent's instructions." });
  if (p.confirmRemoved.length > 0) out.push({ key: "confirm", text: `No longer asks before every call of ${p.confirmRemoved.join(", ")}.` });
  if (p.slotsAdded.length > 0) out.push({ key: "slots", text: `Takes part in other plugins' calls: ${p.slotsAdded.join(", ")}.` });
  return out;
}

/** What blocks the install, one sentence each; nothing when it can be installed. */
export function InstallProblems(props: { plan: InstallPlan }) {
  return (
    <Show when={props.plan.problems.length > 0}>
      <div class={IF_PROBLEMS} role="alert" id="if-problems" data-part="problems">
        <b><Glyph name="triangle-alert" /> It cannot be installed:</b>
        <ul>
          <For each={props.plan.problems}>{(p) => <li data-problem={p.kind}>{problemText(p)}</li>}</For>
        </ul>
      </div>
    </Show>
  );
}

/** What the plan notes without blocking: a local copy that keeps running, and conflicts. */
export function PlanNotes(props: { plan: InstallPlan }) {
  return (
    <>
      <Show when={props.plan.shadowedByLocal}>
        <p class={IF_NOTE} role="note" data-note="shadowed">
          <Glyph name="info" />
          <span>A local folder's plugin with this id is running: it keeps running instead of the installed copy until it is gone from the local folder.</span>
        </p>
      </Show>
      <Show when={props.plan.conflicts.length > 0}>
        <p class={IF_NOTE} role="note" data-note="conflicts">
          <Glyph name="info" />
          <span>It conflicts with {props.plan.conflicts.map((c) => c.name ?? c.id).join(", ")}: both can be installed, but not added to the same workspace.</span>
        </p>
      </Show>
    </>
  );
}

/** The Details column: what the package is and where it came from, which no source owns. */
export function InstallDetails(props: { details: PluginDetails; plan: InstallPlan; path: string; picked: Picked; readAt: number; children?: JSX.Element }) {
  const readAt = () => new Date(props.readAt).toLocaleTimeString(undefined, { timeStyle: "short" });
  return (
    <aside class={MP_SIDE} aria-label="Details">
      <section class={MP_SEC} aria-labelledby="if-det-h" data-part="details">
        <h2 id="if-det-h">Details</h2>
        <dl class={MP_DL}>
          <div class={MP_DL_ROW}>
            <dt class={MP_DT}>Version</dt>
            <dd class={MP_DD}>
              <b>{props.plan.version}</b>
              <Show when={props.plan.replaces}>{(r) => <span class={NMETA}> · replaces {r()}</span>}</Show>
              <span class={NMETA}> · plugin API {props.details.api}</span>
            </dd>
          </div>
          <div class={MP_DL_ROW}>
            <dt class={MP_DT}>Origin</dt>
            <dd class={MP_DD}><span class={BADGE_FILE}><Glyph name="file" /> From a file</span></dd>
          </div>
          <div class={MP_DL_ROW}>
            <dt class={MP_DT}>Picked</dt>
            <dd class={MP_DD}>
              <span class={IF_PATH} data-picked={props.picked}>{props.path}</span> <span class={NMETA}>· read at {readAt()}</span>
            </dd>
          </div>
          <div class={MP_DL_ROW}>
            <dt class={MP_DT}>Signature</dt>
            <dd class={MP_DD}><span class="text-bad-text">Not signed</span> <span class={NMETA}>· no key, so no publisher badge</span></dd>
          </div>
          <div class={MP_DL_ROW}>
            <dt class={MP_DT}>Updates</dt>
            <dd class={MP_DD}><span class="text-xs">None on its own: no source offers this copy. Install a newer file to update it.</span></dd>
          </div>
          <Show when={props.details.license}>{(l) => <div class={MP_DL_ROW}><dt class={MP_DT}>License</dt><dd class={MP_DD}>{l()}</dd></div>}</Show>
          <div class={MP_DL_ROW}><dt class={MP_DT}>Id</dt><dd class={MP_DD_MONO}>{props.details.id}</dd></div>
        </dl>
        <p class={MP_CATNOTE}>Everything on this page comes from the package's plugin.json.</p>
      </section>
      {props.children}
    </aside>
  );
}
