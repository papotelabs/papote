// A tree of components a plugin's render frame answered (frameAnswer.ts), drawn with the real
// components, as a picture: the same code that draws a plugin's view, over a tree nothing runs
// behind. So a plugin that draws mockups or documentation of its screens needs no copy of each
// component in HTML and CSS, and the picture follows the app's own look (theme, density, icons).
//
// It is a picture: the section is `inert` (nothing takes focus, a click or a key), no worker runs,
// no event reaches anything (the tree lists no events), and the tree was read strictly before it
// got here. At its own width, scrolling sideways in a narrower page.

import { ErrorBoundary, Show, createMemo, createSignal, lazy, onCleanup, type JSX } from "solid-js";
import { drawingError } from "../../../state/diagram";
import { diagramWords, fenceNoun } from "./diagramStrings";
import type { WireNode } from "@papote/plugin";
import { ViewRuntime } from "../../../plugins/runtime";
import { FramedContext, createCtx } from "../../plugins/remoteCtx";
import { WandHostContext } from "../../plugins/wandSlots";
import { LinkScopeProvider } from "../../links/LinkScope";
import { GridCellEditContext } from "../GridEditParts";
import { FenceWorkspaceContext } from "./fenceWorkspace";
import { pictureRecords } from "./frameAnswer";

/** Loaded on first use: RemoteNodes draws Markdown, which draws pictures, which draw this. */
const Children = lazy(async () => {
  const { RemoteChildren } = await import("../../plugins/RemoteNodes");
  return { default: RemoteChildren };
});

const FIGURE = "md-ui-picture relative m-0 overflow-x-auto rounded-sm border border-border bg-bg";

/** A runtime that never starts: it holds the tree, and answers nothing. */
function staticRuntime(node: WireNode): ViewRuntime {
  const refused = (): Promise<never> => Promise.reject(new Error("A picture runs nothing."));
  const rt = new ViewRuntime(
    { load: refused, spawn: () => { throw new Error("A picture runs nothing."); }, call: refused },
    { slot: "conversation.card", context: {} },
  );
  // Anything the tree holds that the contract refuses is left out; the rest is drawn.
  rt.tree.apply(pictureRecords(node));
  return rt;
}

/** The picture could not be drawn: said in its place, as a block that was not drawn says it (its boundary logs the error). */
function Undrawable(props: { lang: string; error: unknown }) {
  return <p class="m-0 p-3 text-sm text-muted [overflow-wrap:anywhere]" role="alert" data-diagram-failed={props.lang}>{diagramWords.t(`fence.failed.${fenceNoun(props.lang)}`, { reason: drawingError(props.error) })}</p>;
}

export function UiPicture(props: { workspace: string; plugin: string; lang: string; width: number; node: WireNode; label: string }): JSX.Element {
  // Each tree its own runtime, disposed when the next replaces it or the picture goes.
  const rt = createMemo(() => {
    const made = staticRuntime(props.node);
    onCleanup(() => { made.dispose(); });
    return made;
  });
  const workspaceId = () => props.workspace;
  const [root, setRoot] = createSignal<HTMLElement>();
  const ctx = createMemo(() => createCtx(rt(), 2, root, { workspace: props.workspace, plugin: props.plugin, view: "fence:picture" }));
  return (
    <figure class={FIGURE} data-diagram={props.lang} data-ui-picture="" aria-label={props.label}>
      <section
        class="remote-root"
        style={{ "inline-size": `${String(props.width)}px` }}
        ref={(el) => { el.inert = true; setRoot(el); }}
      >
        <LinkScopeProvider workspace={props.workspace} conversation={null}>
          <FenceWorkspaceContext.Provider value={workspaceId}>
            <GridCellEditContext.Provider value={null}>
              <FramedContext.Provider value={() => false}>
                <WandHostContext.Provider value={undefined}>
                  {/* Its chunk failing to load, or a part throwing, costs the picture only: no view's boundary is above a document's. */}
                  <ErrorBoundary fallback={(error: unknown) => { console.error("A picture could not be drawn:", error); return <Undrawable lang={props.lang} error={error} />; }}>
                    <Show when={rt().tree.rootChildren.length > 0}>
                      <Children ids={rt().tree.rootChildren} ctx={ctx()} />
                    </Show>
                  </ErrorBoundary>
                </WandHostContext.Provider>
              </FramedContext.Provider>
            </GridCellEditContext.Provider>
          </FenceWorkspaceContext.Provider>
        </LinkScopeProvider>
      </section>
    </figure>
  );
}
