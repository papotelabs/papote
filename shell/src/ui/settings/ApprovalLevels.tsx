// Settings › Agents › Approval levels (wiki: Permissions and approval levels › 4, 8): the levels
// the person has, Papote's four (which they may edit and reset) and their own, kept on this computer
// for every workspace. The levels on the left (with **New level**, a copy of the chosen one); the
// chosen level on the right: its name and description, its rules (LevelRules) and, for a level of
// their own, **Delete** (what names it moves to *Only most important*, counted in a dialog first).
// Changes save at once: `settings.saveLevel` with the whole level, then the level is read again
// (`settings.level`) for the rules the server finds can never match.

import { levelToSave, type LevelEntry, type LevelUses, type LevelView } from "../../api/levelWire";
import { For, Show, createSignal, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection, messageOf } from "../../state/client";
import { levelGone, levelSaved, levelsRead, levelsState } from "../../state/levels";
import { DEFAULT_APPROVAL } from "../../state/pame";
import { Button, Dialog, TextField } from "../lib";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { LevelRules } from "./LevelRules";
import { lv, lvCount } from "./levelStrings";
import { LV_HEAD, LV_LAYOUT, LV_MAIN, LV_NAME, LV_NAV, LV_NAV_ITEM } from "./levelsLook";
import { CARD } from "./look";

export function ApprovalLevels() {
  const [current, setCurrent] = createSignal<string>(DEFAULT_APPROVAL);
  const [view, setView] = createSignal<LevelView | null>(null);
  const [loading, setLoading] = createSignal(true);
  const [error, setError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [naming, setNaming] = createSignal<string | null>(null);
  const [deleting, setDeleting] = createSignal<{ level: LevelEntry; uses: LevelUses } | null>(null);

  /** The last level asked for: an older answer, landing after it, is dropped. */
  let ticket = 0;
  const open = async (id: string): Promise<void> => {
    const mine = ++ticket;
    try {
      const v = await connection.request("settings.level", { level: id });
      if (mine !== ticket) return;
      setCurrent(id);
      setView(v);
      setError(null);
    } catch (err) {
      if (mine === ticket) setError(messageOf(err));
    }
  };
  const read = async (id?: string): Promise<void> => {
    try {
      const { levels: all } = await connection.request("settings.levels", {});
      levelsRead(all);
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
      const { level } = await connection.request("settings.saveLevel", { level: levelToSave(next) });
      levelSaved(level);
      await read(level.id);
    });
  const create = (name: string) =>
    // eslint-disable-next-line solid/reactivity -- `act` runs it once, at the press
    act(async () => {
      const { level } = await connection.request("settings.newLevel", { copy: current(), name });
      levelSaved(level);
      setNaming(null);
      await read(level.id);
    });
  const reset = () =>
    // eslint-disable-next-line solid/reactivity -- `act` runs it once, at the press
    act(async () => {
      const { level } = await connection.request("settings.resetLevel", { level: current() });
      levelSaved(level);
      await read(level.id);
    });
  const askDelete = (level: LevelEntry) =>
    act(async () => {
      const uses = await connection.request("settings.levelUses", { level: level.id });
      setDeleting({ level, uses });
    });
  const confirmDelete = () => {
    const d = deleting();
    if (d === null) return Promise.resolve();
    // eslint-disable-next-line solid/reactivity -- `act` runs it once, at the press
    return act(async () => {
      await connection.request("settings.deleteLevel", { level: d.level.id });
      levelGone(d.level.id);
      setDeleting(null);
      await read(DEFAULT_APPROVAL);
    });
  };

  const level = () => view()?.level ?? null;
  const builtIn = () => level()?.builtIn ?? false;

  return (
    <section class={CARD} aria-labelledby="levels-h" aria-busy={loading() || busy()} id="approval-levels" data-part="approval-levels">
      <div>
        <h2 id="levels-h">{lv("title")}</h2>
        <p class="text-xs text-muted">{lv("intro")}</p>
      </div>
      <Show when={error()}>{(m) => <><div class={NOTICE_BAD} role="alert" data-view-error="levels">{m()}</div><InvestigateError surface="settings" area="Approval levels" message={m()} /></>}</Show>
      <Show when={!loading()} fallback={<output class={LOADING_LINE}>{lv("loading")}</output>}>
        <div class={LV_LAYOUT}>
          <nav aria-label={lv("title")}>
            <ul class={LV_NAV}>
              <For each={levelsState.levels}>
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
                <TextField
                  label={lv("description")}
                  value={l().description}
                  disabled={busy()}
                  data-part="level-description"
                  onChange={(e) => { const description = e.currentTarget.value; if (description !== l().description) void save({ ...l(), description }); }}
                />
                {/* Keyed on the level: another level gets its own rules table, without the last one's Try it answer and marked row. */}
                <Show when={l().id} keyed>
                  <LevelRules level={l()} neverUsed={view()?.neverUsed ?? []} busy={busy()} onChange={(next) => { void save(next); }} />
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
  );
}
