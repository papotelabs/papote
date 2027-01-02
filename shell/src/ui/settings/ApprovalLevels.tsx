// Settings › Agents & models › Approval levels (wiki: Permissions and approval levels › 4, 8), for one
// scope: a workspace's own levels, or the template a workspace created later is given. From top
// to bottom, in the order a decision is answered: the locked rows (read only), the scope's Always
// deny list (AlwaysDeny.tsx), then its levels: Papote's four (which the person may edit and reset to
// Papote's rows) and their own. The levels on the left (with **New level**, a copy of the chosen
// one); the chosen level on the right: its name and description, its rules (LevelRules) and, for a
// level of their own, **Delete** (what names it moves to *Only most important*, counted in a dialog
// first). Changes save at once: `settings.saveLevel` with the whole level, then the level is read
// again (`settings.level`) for the rules the server finds can never match. Every call names the
// scope; the agent chips' list (state/levels.ts) follows a change made in the scope it holds. The
// level shown is in the address (`?level=`), the New level form kept as typed (levelKept.ts).

import { levelScope, levelToSave, type LevelEntry, type LevelUses, type LevelView, type Matched } from "../../api/levelWire";
import { For, Show, createEffect, createSignal, on, onMount, untrack } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection, messageOf } from "../../state/client";
import { levelGone, levelSaved } from "../../state/levels";
import { DEFAULT_APPROVAL } from "../../state/pame";
import { Button, Dialog, TextArea, TextField } from "../lib";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { AlwaysDeny } from "./AlwaysDeny";
import { formDraft, forgetForm } from "./formDrafts";
import { showParam, useKeptParam } from "./keptPlace";
import { LEVEL_PARAM, levelForm, levelShown, scopeId } from "./levelKept";
import { LevelRules } from "./LevelRules";
import { lv, lvCount } from "./levelStrings";
import { LV_HEAD, LV_LAYOUT, LV_MAIN, LV_NAME, LV_NAV, LV_NAV_ITEM } from "./levelsLook";
import { LockedRows } from "./LockedRows";
import { CARD } from "./look";

export function ApprovalLevels(props: {
  /** The workspace whose levels are shown; null: the template's. Fixed: the page draws another for another scope. */
  workspace: string | null;
}) {
  // eslint-disable-next-line solid/reactivity -- the scope is fixed for the component's life (the page keys it)
  const ws = props.workspace;
  const scope = levelScope(ws);
  const [levels, setLevels] = createSignal<LevelEntry[]>([]);
  // The level shown is the address's (`?level=`), brought back when the page opens again.
  const shownParam = useKeptParam(LEVEL_PARAM, levelShown, () => scopeId(ws));
  const [current, setCurrent] = createSignal<string>(untrack(shownParam) ?? DEFAULT_APPROVAL);
  /** The New level form, kept as typed while it is open. */
  const newLevel = formDraft(() => levelForm(ws, "new"), { open: "", name: "" });
  const naming = () => (newLevel.get("open") === "" ? null : newLevel.get("name"));
  const setNaming = (name: string | null) => {
    if (name === null) newLevel.clear();
    else { newLevel.set("open", "1"); newLevel.set("name", name); }
  };
  const [view, setView] = createSignal<LevelView | null>(null);
  const [loading, setLoading] = createSignal(true);
  const [error, setError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [deleting, setDeleting] = createSignal<{ level: LevelEntry; uses: LevelUses } | null>(null);
  const [denied, setDenied] = createSignal<readonly string[]>([]);
  const [hit, setHit] = createSignal<Matched | null>(null);

  /** The last level asked for: an older answer, landing after it, is dropped. */
  let ticket = 0;
  const open = async (id: string): Promise<void> => {
    const mine = ++ticket;
    try {
      const v = await connection.request("settings.level", { scope, level: id });
      if (mine !== ticket) return;
      if (id !== current()) setHit(null);
      setCurrent(id);
      setView(v);
      setError(null);
      showParam(LEVEL_PARAM, id === DEFAULT_APPROVAL ? null : id, true);
    } catch (err) {
      if (mine === ticket) setError(messageOf(err));
    }
  };
  const read = async (id?: string): Promise<void> => {
    try {
      const { levels: all } = await connection.request("settings.levels", { scope });
      setLevels(all);
      setError(null);
      const wanted = id ?? current();
      await open(all.some((l) => l.id === wanted) ? wanted : DEFAULT_APPROVAL);
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setLoading(false);
    }
  };
  onMount(() => { void read(); });
  // The address names another level (Back, a link): that one is shown.
  createEffect(on(shownParam, (p) => {
    const wanted = p ?? DEFAULT_APPROVAL;
    if (!loading() && wanted !== current()) void open(levels().some((l) => l.id === wanted) ? wanted : DEFAULT_APPROVAL);
  }, { defer: true }));

  /** Always deny read or changed: a change may hide rules of the level shown, which is read again. */
  let deniedOnce = false;
  const deniedNow = (items: readonly string[]) => {
    setDenied(items);
    setHit(null);
    if (deniedOnce && !loading()) void open(current());
    deniedOnce = true;
  };

  /** Runs one change, keeping the page from a second one meanwhile; the chip's list follows. */
  const act = async (work: () => Promise<void>): Promise<void> => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };

  const save = (next: LevelEntry) =>
    // eslint-disable-next-line solid/reactivity -- `act` runs it once, at the press
    act(async () => {
      const { level } = await connection.request("settings.saveLevel", { scope, level: levelToSave(next) });
      levelSaved(ws, level);
      await read(level.id);
    });
  const create = (name: string) =>
    // eslint-disable-next-line solid/reactivity -- `act` runs it once, at the press
    act(async () => {
      const { level } = await connection.request("settings.newLevel", { scope, copy: current(), name });
      levelSaved(ws, level);
      setNaming(null);
      await read(level.id);
    });
  const reset = () =>
    // eslint-disable-next-line solid/reactivity -- `act` runs it once, at the press
    act(async () => {
      const { level } = await connection.request("settings.resetLevel", { scope, level: current() });
      levelSaved(ws, level);
      await read(level.id);
    });
  const askDelete = (level: LevelEntry) =>
    act(async () => {
      const uses = await connection.request("settings.levelUses", { scope, level: level.id });
      setDeleting({ level, uses });
    });
  const confirmDelete = () => {
    const d = deleting();
    if (d === null) return Promise.resolve();
    // eslint-disable-next-line solid/reactivity -- `act` runs it once, at the press
    return act(async () => {
      await connection.request("settings.deleteLevel", { scope, level: d.level.id });
      levelGone(ws, d.level.id);
      // Its forms' drafts go with it.
      for (const form of ["add-rule", "try"]) forgetForm(levelForm(ws, `${d.level.id}/${form}`));
      setDeleting(null);
      await read(DEFAULT_APPROVAL);
    });
  };

  const level = () => view()?.level ?? null;
  const builtIn = () => level()?.builtIn ?? false;

  return (
    <>
      <LockedRows rows={level()?.locked ?? null} hit={hit()} />
      <AlwaysDeny scope={scope} template={ws === null} hit={hit()} onItems={deniedNow} />
      <section class={CARD} aria-labelledby="levels-h" aria-busy={loading() || busy()} id="approval-levels" data-part="approval-levels" data-level-scope={ws ?? "template"}>
        <div>
          <h2 id="levels-h">{lv("title")}</h2>
          <p class="text-xs text-muted">{lv(ws === null ? "introTemplate" : "intro")}</p>
        </div>
        <Show when={error()}>{(m) => <><div class={NOTICE_BAD} role="alert" data-view-error="levels">{m()}</div><InvestigateError surface="settings" area="Approval levels" message={m()} /></>}</Show>
        <Show when={!loading()} fallback={<output class={LOADING_LINE}>{lv("loading")}</output>}>
          <div class={LV_LAYOUT}>
            <nav aria-label={lv("title")}>
              <ul class={LV_NAV}>
                <For each={levels()}>
                  {(l) => (
                    <li>
                      <Button
                        emphasis="low"
                        class={LV_NAV_ITEM}
                        aria-current={current() === l.id ? "true" : undefined}
                        data-level-id={l.id}
                        disabled={busy()}
                        onPress={() => { void open(l.id); }}
                      >
                        {l.name}
                      </Button>
                    </li>
                  )}
                </For>
              </ul>
              <div class="mbs-2">
                <Show
                  when={naming() !== null}
                  fallback={<Button icon="plus" disabled={busy()} data-action="new-level" onPress={() => { setNaming(""); }}>{lv("new.button")}</Button>}
                >
                  <form
                    class="flex flex-col gap-2"
                    novalidate
                    onSubmit={(e) => { e.preventDefault(); const n = (naming() ?? "").trim(); if (n !== "") void create(n); }}
                  >
                    <TextField
                      label={lv("new.name")}
                      placeholder={lv("new.placeholder")}
                      autoFocus
                      value={naming() ?? ""}
                      onInput={(v) => { setNaming(v); }}
                    />
                    <p class="m-0 text-xs text-muted">{(() => { const n = level()?.name; return n === undefined ? lv("new.copyOfThis") : lv("new.copyOf", { level: n }); })()}</p>
                    <span class="flex gap-2">
                      <Button type="submit" disabled={busy() || (naming() ?? "").trim() === ""} data-action="create-level">{lv("new.create")}</Button>
                      <Button disabled={busy()} onPress={() => { setNaming(null); }}>{lv("cancel")}</Button>
                    </span>
                  </form>
                </Show>
              </div>
            </nav>
            <Show when={level()}>
              {(l) => (
                <div class={LV_MAIN}>
                  <div class={LV_HEAD}>
                    <TextField
                      class={LV_NAME}
                      label={lv("name")}
                      labelHidden
                      value={l().name}
                      disabled={busy()}
                      data-part="level-name"
                      onChange={(e) => {
                        const name = e.currentTarget.value.trim();
                        // A level keeps a name: a cleared field is refused and shows the name again.
                        if (name === "") e.currentTarget.value = l().name;
                        else if (name !== l().name) void save({ ...l(), name });
                      }}
                    />
                    <Show when={builtIn()} fallback={<Button tone="danger" disabled={busy()} data-action="delete-level" onPress={() => { void askDelete(l()); }}>{lv("delete")}</Button>}>
                      <Button disabled={busy()} data-action="reset-level" onPress={() => { void reset(); }}>{lv("reset")}</Button>
                    </Show>
                  </div>
                  <TextArea
                    rows={2}
                    label={lv("description")}
                    value={l().description}
                    disabled={busy()}
                    data-part="level-description"
                    onChange={(e) => { const description = e.currentTarget.value; if (description !== l().description) void save({ ...l(), description }); }}
                  />
                  {/* Keyed on the level: another level gets its own rules table, without the last one's Try it answer and marked row. */}
                  <Show when={l().id} keyed>
                    <LevelRules
                      level={l()}
                      neverUsed={view()?.neverUsed ?? []}
                      busy={busy()}
                      scope={scope}
                      alwaysDeny={denied()}
                      onHit={setHit}
                      onChange={(next) => { void save(next); }}
                    />
                  </Show>
                </div>
              )}
            </Show>
          </div>
        </Show>
        <Dialog open={deleting() !== null} title={lv("delete.title", { level: deleting()?.level.name ?? "" })} size="small" data-dialog="delete-level" onClose={() => { if (!busy()) setDeleting(null); }}>
          <Show when={deleting()}>
            {(d) => (
              <p class="m-0 text-sm" data-part="delete-uses">
                {lv("delete.uses", {
                  conversations: lvCount("delete.conversations", d().uses.conversations),
                  defaults: lvCount("delete.defaults", d().uses.defaults),
                })}
              </p>
            )}
          </Show>
          <div class="flex items-center justify-end gap-2">
            <Button disabled={busy()} onPress={() => { setDeleting(null); }}>{lv("cancel")}</Button>
            <Button tone="danger" disabled={busy()} data-action="confirm-delete-level" onPress={() => { void confirmDelete(); }}>{lv("delete")}</Button>
          </div>
        </Dialog>
      </section>
    </>
  );
}
