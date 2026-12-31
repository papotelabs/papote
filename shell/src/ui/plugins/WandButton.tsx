// The wand button (wiki: Prepared conversations › The wand button): drawn by the shell, never by a
// plugin, wherever a place offers a visible preset: a pane's head, a plugin node or list row that
// names a `menu` place, the New-conversation form (`start`). With one preset that can start, a press
// starts it; otherwise it opens the place's presets as a menu (ShellMenu.tsx, `only: "prepared"`),
// where one lacking a fact is disabled and says what it needs. Not drawn when the place has none, or
// when Settings › Prepared conversations switched its wand off.

import { Show, createMemo } from "solid-js";
import { usePlugins, workFacts } from "../../state/plugins";
import { presetsAt } from "../../state/preparedMenu";
import { usePresets, wandHiddenAt } from "../../state/preparedPresets";
import { runPreset, selectionInTab } from "../../state/preparedStart";
import { prt } from "../../state/preparedStrings";
import { factsOf, openShellMenu } from "../../state/shellMenu";
import { IconButton } from "../lib";
import { belowOf } from "./remoteCtx";

export interface WandProps {
  /** Its workspace; none (Home's No workspace): no presets, no wand. */
  workspace: string | null;
  /** The place, as `normalizePlace` writes it. */
  place: string;
  /** The place's facts (`workspace` and `plugin` are added at the start). */
  context: Readonly<Record<string, unknown>>;
  /** The plugin whose view or pane it stands in, for `when` and the menu's order. */
  owner: string | null;
  /** A list row's wand: out of the tab order (the row's Menu key offers the same presets). */
  inRow?: boolean;
  class?: string;
  /** Called once a preset has opened its conversation. */
  onStarted?: () => void;
  /**
   * Facts read at the press and laid over `context` (the code editor's selected text, too costly
   * to copy on every selection change); `context` then holds a stand-in for each.
   */
  fill?: () => Readonly<Record<string, unknown>>;
  /** Its accessible name, when more precise than "Start a prepared conversation". */
  label?: string;
}

export function WandButton(props: WandProps) {
  const plugins = usePlugins(() => props.workspace);
  const presets = usePresets(() => props.workspace);
  const items = createMemo(() => {
    const workspace = props.workspace;
    if (workspace === null) return [];
    const data = plugins().data;
    return presetsAt(presets(), data, { workspace, place: props.place, context: props.context, file: workFacts(data).file });
  });
  // Settings › Prepared conversations › Show the wand button, off for this place.
  const hidden = () => props.workspace !== null && wandHiddenAt(props.workspace, props.place);
  const single = () => {
    const all = items();
    return all.length === 1 ? all[0] : undefined;
  };
  const press = (e: MouseEvent & { currentTarget: HTMLButtonElement }) => {
    const workspace = props.workspace;
    if (workspace === null) return;
    // A deep copy: the facts a view's store holds may move while the conversation is made.
    const context = factsOf({ ...props.context, ...props.fill?.() });
    const only = single();
    const onStarted = props.onStarted;
    if (only !== undefined && only.missing.length === 0) {
      // Read now, before the dialog or the new conversation takes the focus.
      const selection = selectionInTab();
      const file = workFacts(plugins().data, workspace).file;
      void runPreset({
        workspace,
        place: props.place,
        context,
        ...(selection === undefined ? {} : { selection }),
        ...(file === null ? {} : { file }),
        ...(onStarted ? { onStarted } : {}),
      }, only);
      return;
    }
    openShellMenu({
      workspace,
      place: props.place,
      context,
      owner: props.owner,
      at: belowOf(e.currentTarget),
      returnFocus: e.currentTarget,
      only: "prepared",
      ...(onStarted ? { onStarted } : {}),
    });
  };
  return (
    <Show when={items().length > 0 && !hidden()}>
      <IconButton
        icon="wand"
        label={props.label ?? prt("wand.label")}
        title={(() => { const one = single(); return one ? prt("wand.one", { title: one.preset.title }) : (props.label ?? prt("wand.label")); })()}
        aria-haspopup={single()?.missing.length === 0 ? undefined : "menu"}
        tabIndex={props.inRow === true ? -1 : undefined}
        class={props.class}
        data-action="prepared-wand"
        data-place={props.place}
        onPress={press}
      />
    </Show>
  );
}
