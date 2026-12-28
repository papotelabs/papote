// A file of the workspace shown as an image in a Markdown text (state/markdown.ts's `fileImage`):
// fetched through the Files plugin (state/workspaceImages.ts) once its placeholder nears the
// window, then drawn as an `<img>` on a `data:` URL. The workspace is the one of the place the
// Markdown is drawn in (FenceWorkspaceContext: a plugin's view, a conversation's messages), else
// the one of the address. Outside any workspace, or when the file cannot be read or is no image
// (missing, over 2.5 MiB, no Files plugin), the placeholder stays, with the alt text.

import { Match, Switch, createEffect, createSignal, onCleanup, onMount, useContext } from "solid-js";
import type { MdImageSize } from "../../state/markdownNodes";
import { route } from "../../state/router";
import { workspaceImage } from "../../state/workspaceImages";
import { FenceWorkspaceContext, fenceSlug } from "./diagrams/fenceWorkspace";
import { MdPicture, MdShownImage } from "./MarkdownImages";

type State = { status: "waiting" } | { status: "failed" } | { status: "ready"; url: string };

/** How far from the window a placeholder starts its fetch. */
const NEAR = "400px";

/** `path`: from the workspace's root, as the policy resolved it; `class`: the placeholder's look; `width`, `height`: the size a document's `<img>` asked for. */
export function MdFileImage(props: { class: string; path: string; alt: string } & MdImageSize) {
  const provided = useContext(FenceWorkspaceContext);
  const slug = () => fenceSlug(provided?.(), (() => { const r = route(); return r.name === "workspace" ? r.slug : null; })());
  const [state, setState] = createSignal<State>({ status: "waiting" });
  // Without an observer (an old WebView, a test), fetched at once.
  const [near, setNear] = createSignal(typeof IntersectionObserver === "undefined");
  let placeholder: HTMLSpanElement | undefined;

  onMount(() => {
    if (near() || !placeholder) return;
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      setNear(true);
    }, { rootMargin: NEAR });
    seen.observe(placeholder);
    onCleanup(() => { seen.disconnect(); });
  });

  createEffect(() => {
    if (!near()) return;
    const workspace = slug();
    if (workspace === null) {
      setState({ status: "failed" });
      return;
    }
    let live = true;
    onCleanup(() => { live = false; });
    workspaceImage(workspace, props.path).then(
      (url) => { if (live) setState(url === null ? { status: "failed" } : { status: "ready", url }); },
      () => { if (live) setState({ status: "failed" }); },
    );
  });

  const url = () => { const s = state(); return s.status === "ready" ? s.url : null; };
  return (
    <Switch fallback={<MdPicture ref={(el) => { placeholder = el; }} class={props.class} alt={props.alt} why="loading" />}>
      <Match when={state().status === "failed"}><MdPicture class={props.class} alt={props.alt} why="failed" /></Match>
      <Match when={url()}>
        {(src) => <MdShownImage src={src()} alt={props.alt} width={props.width} height={props.height} onBroken={() => setState({ status: "failed" })} />}
      </Match>
    </Switch>
  );
}
