// The panel's New conversation form: the agent chip (agent, provider, model, effort; wiki: Agent
// protocol, The agent chip), the workspace it lives in (the "In" select, the Home prompt's chip;
// wiki: App shell and workspace, The panel), and the first message. In a workspace it starts
// there and shows no "In" select; on Home the select picks a workspace, or none. The chip's
// choice is sent with `conversation.create`. Images and other files come by Ctrl+V, a drop or
// Attach, held here until Start created the conversation to upload them into.

import { Show, createEffect, createSignal } from "solid-js";
import { admitFiles, admitImages, attachmentCache, draftFiles, draftImages } from "../../state/attach";
import { sortAttachments } from "../../state/attachSort";
import { messageOf, startConversation, useWorkspace, workspaces, type FirstAttachments } from "../../state/client";
import { prepareImage, type DraftImage } from "../../state/draftImages";
import { fwt } from "../../state/fileStrings";
import { browserCodec } from "../../state/imageCodec";
import { LIMITS, WORDS, dataUrl, sniffMime, toBase64 } from "../../state/images";
import { keptRead, keptSignal } from "../../state/kept";
import { startFocus, startPrompt, takeStartPrompt } from "../../state/layout";
import { keptPlaceStore } from "../../state/placeKept";
import { conversationHref, navigate } from "../../state/router";
import { usePlugins } from "../../state/plugins";
import { createOwnFolderChoice, createStartChoice } from "../../state/startChoice";
import { AgentAvatar } from "../brand/Avatar";
import { AgentChip } from "./AgentChip";
import { DraftFileStrip } from "./DraftFileStrip";
import { DraftImageStrip } from "./DraftImageStrip";
import { createImageDrop } from "./imageDrop";
import { createStagedFiles, stagedReads } from "./stagedFiles";
import { OwnFolderSwitch } from "./OwnFolderSwitch";
import { DemoStrip, UnusableStrip } from "./ProviderNotes";
import { Button, Chip, IconButton, Select, TextArea, pickFiles } from "../lib";
import { cx } from "../lib/native";
import { WandButton } from "../plugins/WandButton";
import { anchorToasts } from "../frame/toastAnchor";
import { InvestigateError } from "../InvestigateButton";
import * as I from "./imageLook";
import * as L from "./look";

/** An image of the first message, held here until the conversation exists to upload it into. */
interface Staged {
  key: string;
  blob: Blob;
  /** A `data:` URL for its thumbnail; null until it is read. */
  src: string | null;
}

type Shrunk = { ok: true; blob: Blob; src: string } | { ok: false; error: string };

/**
 * The image as the composer would send it, shrunk or refused with the composer's limits
 * (draftImages.ts `prepareImage`) before its thumbnail is made: a large file is never held
 * whole as a `data:` URL. Its type by its first bytes, as there.
 */
export async function shrink(blob: Blob): Promise<Shrunk> {
  try {
    const mime = sniffMime(new Uint8Array(await blob.slice(0, 16).arrayBuffer()));
    if (mime === null) return { ok: false, error: WORDS.notImage };
    const prepared = await prepareImage(blob, mime, browserCodec);
    if (!prepared.ok) return prepared;
    const src = dataUrl(prepared.mime, toBase64(prepared.bytes));
    if (src === null) return { ok: false, error: WORDS.unreadable };
    return { ok: true, blob: new Blob([prepared.bytes.slice()], { type: prepared.mime }), src };
  } catch {
    // Bytes that cannot be read: refused with a reason, never left "uploading".
    return { ok: false, error: WORDS.unreadable };
  }
}

let nextStaged = 0;

/** The form's images: held in the page, uploaded once Start created the conversation. */
function createStagedImages(admit: () => { ok: true } | { ok: false; reason: string }) {
  const [list, setList] = createSignal<Staged[]>([]);
  const [notice, setNotice] = createSignal<string | null>(null);
  /** `images`: blobs whose first bytes are an image (attachSort.ts); shrink refuses any other. */
  const add = (images: readonly Blob[]) => {
    if (images.length === 0) return;
    const a = admit();
    if (!a.ok) {
      setNotice(a.reason);
      return;
    }
    let said: string | null = null;
    const room = LIMITS.perMessage - list().length;
    if (images.length > room) said = WORDS.tooMany;
    // A `data:` URL, not an object URL: the page's policy (img-src 'self' data: https:) has no `blob:`.
    const taken = images.slice(0, Math.max(0, room)).map((blob) => ({ key: `new-${++nextStaged}`, blob, src: null }));
    setNotice(said);
    setList((l) => [...l, ...taken]);
    for (const t of taken) {
      void shrink(t.blob).then((r) => {
        if (r.ok) {
          // The shrunk copy replaces the file: it is what Start uploads.
          setList((l) => l.map((s) => (s.key === t.key ? { ...s, blob: r.blob, src: r.src } : s)));
          return;
        }
        setList((l) => l.filter((s) => s.key !== t.key));
        setNotice(r.error);
      });
    }
  };
  const remove = (key: string) => {
    setList((l) => l.filter((s) => s.key !== key));
  };
  /** As the composer's strip draws them. */
  const shown = (): DraftImage[] =>
    list().map((s) => ({ key: s.key, state: s.src === null ? "uploading" : "ready", src: s.src, mime: null, width: 0, height: 0, attachment: null, error: null }));
  return { list, notice, add, remove, shown, ...stagedReads(() => list(), admit) };
}

const OK = { ok: true } as const;

/**
 * The form's images and files, uploaded into the new conversation as its composer's draft (one
 * that fails stays there), images first; none: undefined.
 */
function firstAttachments(images: readonly Blob[], files: readonly Blob[]): FirstAttachments | undefined {
  if (images.length === 0 && files.length === 0) return undefined;
  // The files the message takes: a failed upload stays in the draft as a chip, to retry.
  let submitted = new Set<string>();
  return {
    upload: async (conversation) => {
      await Promise.all([draftImages.attach(conversation, images, "pick", OK), draftFiles.attach(conversation, files, OK)]);
      const ready = draftFiles.ready(conversation);
      submitted = new Set(ready.map((f) => f.key));
      return [...draftImages.ready(conversation).map((i) => i.attachment), ...ready.map((f) => f.attachment)];
    },
    sent: (conversation) => {
      for (const image of draftImages.ready(conversation)) if (image.src) attachmentCache.put(image.attachment, image.src);
      draftImages.clear(conversation);
      draftFiles.sent(conversation, submitted);
    },
  };
}

/** The select's value for "No workspace": a slug never starts with `-`. */
const NONE = "-none";

/** The place `start` has no facts of its own: `{workspace}` and `{plugin}` only. */
const NO_FACTS: Readonly<Record<string, unknown>> = {};

/** The message typed, per place the form is in (Home, or a workspace): a draft, removed when started or cancelled. */
const startText = keptPlaceStore("dock.start.text", "", keptRead.text(100_000), { draft: true });
/** The In select's choice on Home, on this machine: NONE is "No workspace". */
const [inKept, setInKept] = keptSignal("dock.start.in", NONE, keptRead.text(200));

export function StartForm(props: { frame: string | null; onCancel: () => void; onStarted: () => void }) {
  const text = () => startText.get(props.frame);
  const setText = (value: string) => { startText.set(props.frame, value); };
  // The In select's choice, shown only outside any workspace (Home); a workspace gone is "No workspace".
  const picked = (): string | null => {
    const slug = inKept();
    return slug !== NONE && workspaces.list.some((w) => w.slug === slug) ? slug : null;
  };
  const setPicked = (slug: string | null) => { setInKept(slug ?? NONE); };
  /** Where it starts: the frame's workspace when there is one, else the In select's choice. */
  const where = () => props.frame ?? picked();
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const pame = createStartChoice(where, "new");
  const plugins = usePlugins(where);
  const snapshot = useWorkspace(where);
  const ownFolder = createOwnFolderChoice(where, () => plugins().data, () => snapshot().data?.workspace.settings);
  const whereName = () => {
    const slug = where();
    return slug === null ? "outside any workspace" : `in ${workspaces.list.find((w) => w.slug === slug)?.name ?? slug}`;
  };
  const images = createStagedImages(() => {
    const v = pame.value();
    return v === null ? { ok: true } : admitImages(v);
  });
  const files = createStagedFiles(() => admitFiles(where()));
  /** Attachments whose first bytes are still being read to tell images from files: Start waits for them. */
  const [sorting, setSorting] = createSignal(0);
  /** Images go to the thumbnails (if the agent's model reads them), anything else to the file chips. */
  const attach = (blobs: readonly Blob[]) => {
    if (blobs.length === 0) return;
    setSorting((n) => n + 1);
    void sortAttachments(blobs).then((sorted) => {
      images.add(sorted.images);
      files.add(sorted.files);
    }).finally(() => { setSorting((n) => n - 1); });
  };
  const drop = createImageDrop(attach, attach);
  let box: HTMLTextAreaElement | undefined;
  // The message box takes the focus as the form opens, and again when asked while it is open
  // (layout.ts startNewConversation): a browser ignores `autofocus` on an element added after load.
  createEffect(() => {
    startFocus();
    box?.focus();
  });
  // A prompt handed to the form as it opens (layout.ts startNewConversationWith): in the box, never sent.
  createEffect(() => {
    const given = startPrompt();
    if (given === null) return;
    setText(given.text);
    takeStartPrompt();
  });
  const canStart = () =>
    !busy() &&
    sorting() === 0 &&
    images.refused() === null &&
    files.refused() === null &&
    (text().trim() !== "" || images.list().length > 0 || files.list().length > 0);
  const start = async (e: SubmitEvent) => {
    e.preventDefault();
    const message = text().trim();
    if (!canStart()) return;
    setBusy(true);
    setError(null);
    const workspace = where();
    const choice = pame.patch();
    try {
      const id = await startConversation(workspace, message, choice, firstAttachments(images.blobs(), files.blobs()), ownFolder.value());
      startText.forget(props.frame);
      props.onStarted();
      navigate(conversationHref(props.frame, id, workspace));
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <section class={L.CV} id="cv-new" aria-label="New conversation">
      {/* Drawn as the open conversation's header: the chosen agent's avatar beside the title, the chip without its own. */}
      <div class={L.CONVO_HEAD} ref={anchorToasts}>
        <IconButton icon="arrow-left" label="Back to the list" class="back-btn" onPress={() => { props.onCancel(); }} />
        <Show when={pame.value()} fallback={<span class={L.FACE_PENDING} aria-hidden="true" />}>
          {(v) => <AgentAvatar name={v().agent} workspace={where()} size={24} />}
        </Show>
        <div class={L.CV_ID}>
          <div class={L.CONVO_TITLE}><span class={L.CONVO_TITLE_TEXT}>New conversation</span></div>
          <div class={L.CV_SUB}>
            <Show when={pame.value()} fallback={<span class={L.CV_META}>with the Assistant,</span>}>
              {(v) => <AgentChip value={v()} workspace={where()} panelId="pame-new" noAvatar onChoose={pame.choose} />}
            </Show>
            <span class={L.CV_META}>{whereName()}</span>
          </div>
        </div>
      </div>
      <form
        class={L.START_FORM}
        data-dropping={drop.dragging() ? "" : undefined}
        onSubmit={(e) => void start(e)}
        onDragEnter={drop.onDragEnter}
        onDragOver={drop.onDragOver}
        onDragLeave={drop.onDragLeave}
        onDrop={drop.onDrop}
      >
        <Show when={props.frame === null}>
          <label class={L.LABEL}>
            In
            <Select
              data-field="in"
              value={picked() ?? NONE}
              options={[{ value: NONE, label: "No workspace (only the Assistant)" }, ...workspaces.list.map((w) => ({ value: w.slug, label: w.name }))]}
              onChange={(v) => { setPicked(v === NONE ? null : v); }}
            />
          </label>
        </Show>
        <Show when={images.list().length > 0}>
          <DraftImageStrip images={images.shown()} onRemove={(key) => { images.remove(key); }} />
        </Show>
        <Show when={files.list().length > 0}>
          <DraftFileStrip files={files.shown()} onRemove={(key) => { files.remove(key); }} focusBox={() => { box?.focus(); }} />
        </Show>
        <label class={cx(L.LABEL, drop.dragging() && I.DROPPING)}>
          Message
          <TextArea
            rows={4}
            grow={0.5}
            placeholder="Ask or change anything…"
            value={text()}
            onInput={(v) => { setText(v); }}
            onPaste={drop.onPaste}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
                e.preventDefault();
                e.currentTarget.form?.requestSubmit();
              }
            }}
            ref={box}
          />
        </label>
        <Show when={drop.dragging()}><p class={I.DROP_HINT} aria-hidden="true">{fwt("drop.hint")}</p></Show>
        <Show when={images.refused() ?? images.notice()}>{(m) => <p class={I.NOTICE} role="alert" data-image-notice>{m()}</p>}</Show>
        <Show when={files.refused() ?? files.notice()}>{(m) => <p class={I.NOTICE} role="alert" data-file-notice>{m()}</p>}</Show>
        <Show when={where()}>{(ws) => <OwnFolderSwitch choice={ownFolder} workspace={ws()} />}</Show>
        <Show when={pame.value()}>{(v) => <DemoStrip provider={v().provider} />}</Show>
        <Show when={pame.value()}>{(v) => <UnusableStrip provider={v().provider} />}</Show>
        <Show when={error()}>{(m) => <><p class="text-xs text-bad-text" role="alert">{m()}</p><InvestigateError surface="conversation-panel" area="New conversation form: send" message={m()} /></>}</Show>
        <div class={L.FORM_ROW}>
          <WandButton workspace={where()} place="start" context={NO_FACTS} owner={null} onStarted={() => { props.onStarted(); }} />
          <Chip
            icon="paperclip"
            aria-label="Attach"
            title={fwt("attach.title")}
            data-action="attach"
            onPress={() => { void pickFiles({ accept: "", multiple: true }).then(attach); }}
          />
          <span class="flex-1" />
          {/* Cancel drops the draft; Back to the list keeps it for the next ＋ New. */}
          <Button size="large" emphasis="low" onPress={() => { startText.forget(props.frame); props.onCancel(); }}>Cancel</Button>
          <Button size="large" tone="primary" type="submit" disabled={!canStart()}>Start ↵</Button>
        </div>
      </form>
    </section>
  );
}
