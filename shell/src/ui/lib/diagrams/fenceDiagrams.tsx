// What a Markdown document draws as pictures (wiki: Diagrams plugin): the fence languages the
// workspace's plugins draw through `shell.fence`, each in its plugin's render frame. The shell
// draws none of its own: with no plugin for a language, or in no workspace, a fenced block is code.
// The workspace is the one of the place the Markdown is drawn in (FenceWorkspaceContext: a plugin's
// view, a conversation's messages), so a card or a reply draws its pictures on any address; with
// none provided, the one of the address (`/w/<ws>`). Shared by `ui-markdown` (Markdown.tsx) and an
// agent's reply (MessageMarkdown.tsx).

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { Show, createMemo, useContext, type Accessor } from "solid-js";
import { fenceOwners } from "../../../plugins/fences";
import { useTopic } from "../../../state/client";
import { route } from "../../../state/router";
import { DOC_LOOK } from "../markdownLook";
import type { MdDraw } from "../MarkdownTree";
import { diagramWords } from "./diagramStrings";
import { FenceWorkspaceContext, fenceSlug } from "./fenceWorkspace";
import { FrameDiagram, type FenceDrawer } from "./MarkdownDiagram";

export type DiagramDraw = NonNullable<MdDraw["diagram"]>;

type Fences = Map<string, FenceDrawer>;

/** Whether two fence tables name the same drawers: a snapshot patch elsewhere redraws nothing. */
function sameFences(a: Fences, b: Fences): boolean {
  if (a.size !== b.size) return false;
  for (const [lang, x] of a) {
    const y = b.get(lang);
    if (y?.workspace !== x.workspace || y.plugin !== x.plugin || y.frame !== x.frame) return false;
  }
  return true;
}

/** The diagrams of the workspace the Markdown is drawn in (FenceWorkspaceContext), else the one the address is in, none when no plugin draws any; read it in a tracking scope (MdBlocks'). */
export function useFenceDiagrams(): Accessor<DiagramDraw | undefined> {
  const provided = useContext(FenceWorkspaceContext);
  const slug = () => fenceSlug(provided?.(), (() => { const r = route(); return r.name === "workspace" ? r.slug : null; })());
  const plugins = useTopic<PluginsSnapshot>(() => { const s = slug(); return s === null ? null : `workspace/${s}/plugins`; });
  const fences = createMemo<Fences>(
    () => {
      const ws = slug();
      const out: Fences = new Map();
      if (ws === null) return out;
      for (const [lang, o] of fenceOwners(plugins().data)) out.set(lang, { workspace: ws, plugin: o.plugin.id, frame: o.fence.frame });
      return out;
    },
    new Map(),
    { equals: sameFences },
  );
  // A language whose plugin just went is code until the document is drawn again.
  const draw = (lang: string, source: string) => (
    <Show when={fences().get(lang)} fallback={<pre class={DOC_LOOK.pre} role="group" aria-label={diagramWords.t("fence.source")} tabindex="0" data-lang={lang}><code class={DOC_LOOK.preCode}>{source}</code></pre>}>
      {(o) => <FrameDiagram lang={lang} source={source} drawer={o()} others={(other) => fences().get(other)} />}
    </Show>
  );
  return createMemo(() => {
    const owners = fences();
    return owners.size === 0 ? undefined : { langs: new Set(owners.keys()), draw };
  });
}
