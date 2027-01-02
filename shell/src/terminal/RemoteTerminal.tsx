// `ui-terminal`, as a plugin view places it (wiki: Terminal widget, "The node"): the shell draws
// TerminalWidget for the node's `session`, and runs the view's commands on it. The wire is the
// shell's, never the view's: the `pty.*` reader (serverWire.ts) on the shell's connection, bound
// to the workspace, plugin and view the node was mounted in (the view's context, not a prop).

import { Show, createEffect, createSignal, onCleanup } from "solid-js";
import { connection } from "../state/client";
import { viewsTold } from "../state/viewsOpen";
import { textOf } from "../plugins/components";
import { currentLocale } from "../state/locale";
import { flag, type Part } from "../ui/plugins/remoteCtx";
import { runCommand } from "./commands";
import { keptIdOf } from "../editor/keptWidget";
import { cursorStyleOf, fontSizeOf, scrollbackOf } from "./input";
import { TERM, TERM_NOTE } from "./look";
import { t } from "./strings";
import { createPtyRouter, type PtyRouter } from "./serverWire";
import { TerminalWidget, type TerminalApi } from "./TerminalWidget";
import { unavailableWire, type TerminalWire } from "./wire";

/** The streams of every terminal on the shell's connection, made with the first one. */
let router: PtyRouter | null = null;

/** The wire for a node of `view` of `plugin` in `workspace`; one mounted outside a view cannot attach. */
function wireFor(workspace: string, plugin: string, view: string): TerminalWire {
  if (workspace === "" || plugin === "" || view === "") return unavailableWire(t("term.noView"));
  router ??= createPtyRouter({
    isReady: () => connection.isReady(),
    request: (method, params) => connection.request(method, params),
    onPty: (handler) => connection.onPty(handler),
    onReady: (handler) => connection.onReady(handler),
    onLost: (handler) => connection.onLost(handler),
    viewTold: viewsTold,
  });
  return router.wire({ workspace, plugin, view });
}

export const RemoteTerminal: Part = (props) => {
  const id = () => props.node.id;
  const p = () => props.node.props;
  const label = () => textOf(p().label);
  const [api, setApi] = createSignal<TerminalApi | null>(null);
  // Read once: the context of a mounted view does not change.
  // eslint-disable-next-line solid/reactivity -- the view's place, fixed for its life
  const wire = wireFor(props.ctx.workspace, props.ctx.plugin, props.ctx.view);
  const emit = (name: string, payload: unknown) => { props.ctx.rt.event(id(), name, payload); };
  const command = (name: string, args: Record<string, unknown>) => runCommand(api(), name, args, emit);
  const shown = (a: TerminalApi) => {
    setApi(a);
    onCleanup(props.ctx.rt.registerTarget(id(), command));
  };
  // A node without a label is drawn as invalid; it still answers commands (and refuses unknown ones).
  createEffect(() => {
    if (label() === "") onCleanup(props.ctx.rt.registerTarget(id(), command));
  });
  return (
    <Show
      when={label() !== ""}
      fallback={
        <div class={TERM} data-node={id()}>
          <p class={TERM_NOTE} role="alert">{t("term.invalid", { missing: "label" })}</p>
        </div>
      }
    >
      <TerminalWidget
        wire={wire}
        id={`${props.ctx.domId}-term-${id()}`}
        session={textOf(p().session)}
        label={label()}
        readOnly={flag(p().readOnly)}
        fontSize={fontSizeOf(p().fontSize)}
        fontFamily={textOf(p().fontFamily) || undefined}
        cursorStyle={cursorStyleOf(p().cursorStyle)}
        cursorBlink={p().cursorBlink === undefined ? true : flag(p().cursorBlink)}
        scrollback={scrollbackOf(p().scrollback)}
        placeholder={textOf(p().placeholder)}
        autoFocus={flag(p().autoFocus)}
        focusRoot={() => props.ctx.root()}
        copyOnSelect={flag(p().copyOnSelect)}
        warnMultilinePaste={p().warnMultilinePaste === undefined ? true : flag(p().warnMultilinePaste)}
        links={p().links === undefined ? true : flag(p().links)}
        cwd={p().cwd === undefined ? undefined : textOf(p().cwd)}
        locale={currentLocale()}
        emit={emit}
        onApi={shown}
        frameRef={(el) => { props.ctx.setEl(id(), el); }}
        keptId={keptIdOf(props.ctx, textOf(p().session))}
      />
    </Show>
  );
};
