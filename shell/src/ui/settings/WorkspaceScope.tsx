// The workspace picker of a Settings page about one workspace: a chip, "in <avatar> Dev ▾" (This
// workspace, Agents) or "Plugins of <avatar> Dev ▾" (Keyboard shortcuts), opening a popover that
// lists the workspaces, the shown one marked. Picking one changes only `?ws=`: the page stays,
// with the other workspace's settings (mockup generic/settings-workspace.html `#ws-pop`, "Settings
// of"; settings-agents.html `.ag-scope`). The header's switcher, by contrast, opens a workspace.
// The popover is the library's (Escape, a press outside, focus back to the chip); the list is a
// Listbox (↑ ↓ Home End, typed letters, Enter).

import type { Workspace } from "@bindings/Workspace";
import { Match, Switch, createMemo, createSignal, createUniqueId, onMount } from "solid-js";
import { workspaces } from "../../state/client";
import { formatCost } from "../../state/format";
import { navigate, route, searchParam, settingsScopeHref, showAddedParam } from "../../state/router";
import { DEFAULT_PAGE } from "../../state/settingsCategories";
import { capIsSet } from "../../state/settingsForm";
import { wt, wtCount } from "../../state/workspaceStrings";
import { WorkspaceAvatar } from "../brand/Avatar";
import { Loader } from "../brand/Loader";
import { Chip, Listbox, Popover, type FullChoice } from "../lib";
import { POP_LABEL } from "../dock/look";
import { SCOPE_NOTE, SCOPE_NOTE_BAD, SCOPE_POP } from "./look";

/** How long after a pick the page drawn for the picked workspace may still take focus. */
const REFOCUS_MS = 3000;

/**
 * Set by a pick: the page is drawn again for the picked workspace once its snapshot arrives, and
 * the chip it draws takes focus, as the one pressed would have had it back. Used once.
 */
let refocus: { slug: string; until: number } | null = null;

/** A row's per-turn cap ("40 steps · $5.00 per turn"), naming only the limits that cap: 0 is no cap. */
export function capsDetail(s: Pick<Workspace["settings"], "maxStepsPerTurn" | "maxCostPerTurn">): string {
  const steps = capIsSet(s.maxStepsPerTurn);
  const cost = formatCost(s.maxCostPerTurn * 1_000_000);
  if (steps && capIsSet(s.maxCostPerTurn)) return wtCount("scope.caps", s.maxStepsPerTurn, { cost });
  if (steps) return wtCount("scope.capsSteps", s.maxStepsPerTurn);
  if (capIsSet(s.maxCostPerTurn)) return wt("scope.capsCost", { cost });
  return wt("scope.capsNone");
}

/** Which page it heads: its words ("in" and "Settings of", or "Plugins of"). */
export type ScopeKind = "settings" | "plugins";

export function WorkspaceScope(props: { workspace: Workspace; kind?: ScopeKind }) {
  const kind = () => props.kind ?? "settings";
  const [open, setOpen] = createSignal(false);
  const [chip, setChip] = createSignal<HTMLElement>();
  const panelId = createUniqueId();
  const headingId = createUniqueId();

  const options = createMemo((): FullChoice[] =>
    workspaces.list.map((w) => ({
      value: w.slug,
      label: w.name,
      // Each row says the workspace's per-turn cap, as the mockup's "Settings of" list; "Plugins of" names only.
      detail: kind() === "settings" ? capsDetail(w.settings) : undefined,
    })),
  );
  const avatarOf = (slug: string) => workspaces.list.find((w) => w.slug === slug)?.avatar ?? null;

  onMount(() => {
    const r = refocus;
    if (r?.slug !== props.workspace.slug) return;
    refocus = null;
    if (performance.now() <= r.until) chip()?.focus();
  });

  const pick = (slug: string) => {
    setOpen(false);
    if (slug === props.workspace.slug) return;
    refocus = { slug, until: performance.now() + REFOCUS_MS };
    navigate(settingsScopeHref(route(), DEFAULT_PAGE, slug, searchParam(), showAddedParam()));
  };

  return (
    <>
      <Chip
        ref={setChip}
        caret
        size="large"
        aria-controls={panelId}
        aria-label={wt(`scope.${kind()}.label`, { name: props.workspace.name })}
        data-action="switch-settings-workspace"
        data-workspace={props.workspace.slug}
        onPress={() => setOpen(!open())}
      >
        {wt(`scope.${kind()}.lead`)}{" "}
        <WorkspaceAvatar slug={props.workspace.slug} avatar={props.workspace.avatar} size={20} />
        <span class="min-inline-0 truncate" title={props.workspace.name}>{props.workspace.name}</span>
      </Chip>
      <Popover
        open={open()}
        anchor={chip()}
        placement="bottom-start"
        label={wt(`scope.${kind()}.heading`)}
        id={panelId}
        class={SCOPE_POP}
        data-picker="settings-workspace"
        onClose={() => setOpen(false)}
      >
        <h2 class={POP_LABEL} id={headingId}>{wt(`scope.${kind()}.heading`)}</h2>
        <Switch>
          <Match when={workspaces.status === "loading"}>
            <output class={SCOPE_NOTE}><Loader size={16} decorative /> {wt("scope.loading")}</output>
          </Match>
          <Match when={workspaces.status === "error"}>
            <p class={SCOPE_NOTE_BAD} role="alert">{wt("scope.failed", { message: workspaces.error ?? "" })}</p>
          </Match>
          <Match when={options().length === 0}>
            <p class={SCOPE_NOTE}>{wt("scope.none")}</p>
          </Match>
          <Match when={true}>
            <Listbox
              aria-labelledby={headingId}
              value={props.workspace.slug}
              options={options()}
              lead={(o) => <WorkspaceAvatar slug={o.value} avatar={avatarOf(o.value)} size={28} />}
              onChange={pick}
            />
          </Match>
        </Switch>
      </Popover>
    </>
  );
}
