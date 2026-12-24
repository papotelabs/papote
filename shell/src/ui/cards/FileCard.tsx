// The `file` card (`papote.show_file`): files the agent shows the person, the screenshots above
// all. The turn does not wait and the card has no status. The caption, if any, comes first; each
// image is a thumbnail that fits the conversation's width (its bytes from `attachment.get`,
// through the cache of sent images), a button that opens it larger in the shell's image dialog;
// each other file is a chip with its name, type and size that saves the file on a press
// (`attachment.getFile`, in slices). An image the server no longer has, or that could not be
// fetched, says so in the same place; a chip that could not be saved says why under it.

import type { Card } from "@bindings/Card";
import type { ShownFile } from "@bindings/ShownFile";
import { For, Match, Show, Switch, createResource, createSignal } from "solid-js";
import { CATALOGUE_LOCALE } from "../../state/catalog";
import { attachmentCache } from "../../state/attach";
import type { Loaded } from "../../state/attachmentCache";
import { messageOf } from "../../state/client";
import { fcs } from "../../state/fileCardStrings";
import { downloadShownFile } from "../../state/shownFile";
import { formatBytes } from "../../state/usage";
import { ImageDialog } from "../dock/ImageDialog";
import { EXPLAIN_IN_ROW, ExplainHere } from "../ExplainButton";
import { Button, Glyph } from "../lib";
import { cx } from "../lib/native";
import { BADGE_CORE } from "../look";
import { LINE_MUTED, XCARD, XCARD_BODY, XCARD_HEAD } from "./look";
import * as L from "./fileCardLook";

type FileRecord = Extract<Card, { kind: "file" }>;

/** The card's accessible name: the file's name for one, else how many. */
export function fileCardLabel(files: readonly ShownFile[]): string {
  const [first] = files;
  return files.length === 1 && first ? fcs("card.one", { name: first.name }) : fcs("card.many", { count: files.length });
}

/** One image: a thumbnail button, or the words for why there is none. */
function ShownImage(props: { conversation: string; file: ShownFile; onOpen: (src: string, title: string) => void }) {
  // The cache settles every fetch; a rejection anyway reads as a failure, never as a thrown read.
  const [loaded] = createResource((): Promise<Loaded> => attachmentCache.get(props.conversation, props.file.attachment).catch((): Loaded => ({ kind: "failed" })));
  const readySrc = () => { const l = loaded(); return l?.kind === "ready" ? l.src : null; };
  return (
    <div class={L.IMAGE_SLOT} data-file-image={props.file.attachment}>
      <Switch>
        <Match when={readySrc()}>
          {(src) => (
            <Button class={L.IMAGE_BUTTON} emphasis="low" label={props.file.name} title={props.file.path} onPress={() => { props.onOpen(src(), props.file.name); }}>
              <img class={L.IMAGE} src={src()} alt={fcs("image.alt", { name: props.file.name })} />
            </Button>
          )}
        </Match>
        <Match when={loaded()?.kind === "gone"}>
          <div class={L.IMAGE_BOX} role="img" aria-label={fcs("image.gone", { name: props.file.name })} data-unavailable>
            {fcs("image.gone", { name: props.file.name })}
          </div>
        </Match>
        <Match when={loaded()?.kind === "failed"}>
          <div class={L.IMAGE_BOX} role="img" aria-label={fcs("image.failed", { name: props.file.name })} data-failed>
            {fcs("image.failed", { name: props.file.name })}
          </div>
        </Match>
        <Match when={true}>
          <div class={L.IMAGE_BOX} role="img" aria-label={fcs("image.loading", { name: props.file.name })} aria-busy="true" data-loading />
        </Match>
      </Switch>
    </div>
  );
}

/** One file that is no image: a chip whose press saves it. */
function ShownChip(props: { conversation: string; file: ShownFile }) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const save = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      await downloadShownFile(props.conversation, props.file.attachment, props.file.name, props.file.mime);
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };
  const detail = () => fcs("chip.detail", { type: props.file.mime, size: formatBytes(props.file.bytes, CATALOGUE_LOCALE) });
  return (
    <li class={L.CHIP_ITEM} data-file={props.file.attachment}>
      <Button
        class={L.CHIP}
        icon="file"
        disabled={busy()}
        label={busy() ? fcs("chip.saving", { name: props.file.name }) : fcs("chip.save", { name: props.file.name })}
        title={props.file.path}
        data-action="file-save"
        onPress={() => void save()}
      >
        <span class={L.CHIP_NAME}>{props.file.name}</span>
        <span class={L.CHIP_DETAIL} aria-hidden="true">{detail()}</span>
      </Button>
      <Show when={error()}>
        {(e) => <span class="text-xs text-bad-text" role="alert">{fcs("chip.failed", { name: props.file.name, error: e() })}</span>}
      </Show>
    </li>
  );
}

export function FileCard(props: { card: FileRecord }) {
  const files = () => props.card.data.files;
  const images = () => files().filter((f) => f.image);
  const others = () => files().filter((f) => !f.image);
  const [shown, setShown] = createSignal<{ src: string; title: string } | null>(null);
  return (
    <fieldset class={cx(XCARD, "m-0 min-inline-0 p-0")} aria-label={fileCardLabel(files())} data-file-card="">
      <div class={XCARD_HEAD}>
        <Glyph name="file" />
        <Show when={props.card.data.caption} fallback={<b>{fileCardLabel(files())}</b>}>
          {(caption) => <span class="min-inline-0 whitespace-pre-wrap [overflow-wrap:anywhere]" data-file-caption="">{caption()}</span>}
        </Show>
        <span class="flex-1" />
        <span class={BADGE_CORE}>{fcs("card.badge")}</span>
        <ExplainHere class={EXPLAIN_IN_ROW} />
      </div>
      <div class={XCARD_BODY}>
        <Show when={images().length > 0}>
          <div class={L.IMAGES} data-file-images="">
            <For each={images()}>
              {(file) => <ShownImage conversation={props.card.conversationId} file={file} onOpen={(src, title) => { setShown({ src, title }); }} />}
            </For>
          </div>
        </Show>
        <Show when={others().length > 0}>
          <ul class={L.CHIPS} aria-label={fcs("list")} data-file-chips="">
            <For each={others()}>{(file) => <ShownChip conversation={props.card.conversationId} file={file} />}</For>
          </ul>
        </Show>
        <Show when={files().length === 0}>
          <span class={LINE_MUTED}>{fcs("card.many", { count: 0 })}</span>
        </Show>
      </div>
      <ImageDialog src={shown()?.src ?? null} title={shown()?.title ?? ""} onClose={() => { setShown(null); }} />
    </fieldset>
  );
}
