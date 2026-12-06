// The panel's New conversation form: the agent chip (agent, provider, model, effort; wiki: Agent
// protocol, The agent chip), the workspace it lives in (the "In" select, the Home prompt's chip;
// wiki: App shell and workspace, The panel), and the first message. In a workspace it starts
// there and shows no "In" select; on Home the select picks a workspace, or none. The chip's
// choice is sent with `conversation.create`.

import { Show, createEffect, createSignal, untrack } from "solid-js";
import { admitImages, attachmentCache, draftImages } from "../../state/attach";
import { messageOf, startConversation, workspaces, type FirstImages } from "../../state/client";
import type { DraftImage } from "../../state/draftImages";
import { LIMITS, WORDS, dragHasFiles, pastedImages } from "../../state/images";
import { startFocus } from "../../state/layout";
import { conversationHref, navigate } from "../../state/router";
import { createStartChoice } from "../../state/startChoice";
import { AgentAvatar } from "../brand/Avatar";
import { AgentChip } from "./AgentChip";
import { IMAGE_TYPES } from "./Composer";
import { DraftImageStrip } from "./DraftImageStrip";
import { DemoStrip } from "./ProviderNotes";
import { Button, Chip, IconButton, Select, TextArea, pickFiles } from "../lib";
import { cx } from "../lib/native";
import { WandButton } from "../plugins/WandButton";
import * as I from "./imageLook";
import * as L from "./look";

/** An image of the first message, held here until the conversation exists to upload it into. */
interface Staged {
  key: string;
  blob: Blob;
  /** A `data:` URL for its thumbnail; null until it is read. */
  src: string | null;
}

let nextStaged = 0;

/** The blob as a `data:` URL; null when it cannot be read. */
function readDataUrl(blob: Blob): Promise<string | null> {
  return new Promise((resolve) => {
    const reader = new FileReader();
    reader.onload = () => { resolve(typeof reader.result === "string" ? reader.result : null); };
    reader.onerror = () => { resolve(null); };
    reader.readAsDataURL(blob);
  });
}

/** The form's images: held in the page, uploaded once Start created the conversation. */
function createStagedImages(admit: () => { ok: true } | { ok: false; reason: string }) {
  const [list, setList] = createSignal<Staged[]>([]);
  const [notice, setNotice] = createSignal<string | null>(null);
  const add = (blobs: readonly Blob[], quiet: boolean) => {
    if (blobs.length === 0) return;
    const a = admit();
    if (!a.ok) {
      setNotice(a.reason);
      return;
    }
    const images = blobs.filter((b) => b.type.startsWith("image/"));
    let said: string | null = !quiet && images.length < blobs.length ? WORDS.notImage : null;
    const room = LIMITS.perMessage - list().length;
    if (images.length > room) said = WORDS.tooMany;
    // A `data:` URL, not an object URL: the page's policy (img-src 'self' data:) has no `blob:`.
    const taken = images.slice(0, Math.max(0, room)).map((blob) => ({ key: `new-${++nextStaged}`, blob, src: null }));
    setNotice(said);
    setList((l) => [...l, ...taken]);
    for (const t of taken) {
      void readDataUrl(t.blob).then((src) => {
        setList((l) => l.map((s) => (s.key === t.key ? { ...s, src } : s)));
      });
    }
  };
  const remove = (key: string) => {
    setList((l) => l.filter((s) => s.key !== key));
  };
  /** As the composer's strip draws them. */
  const shown = (): DraftImage[] =>
    list().map((s) => ({ key: s.key, state: s.src === null ? "uploading" : "ready", src: s.src, mime: null, width: 0, height: 0, attachment: null, error: null }));
  /** Uploads them into the new conversation, as its composer's draft (a failed one stays there). */
  const upload = (): FirstImages | undefined => {
    const blobs = untrack(() => list().map((s) => s.blob));
    if (blobs.length === 0) return undefined;
    return {
      upload: async (conversation) => {
        await draftImages.attach(conversation, blobs, "pick", { ok: true });
        return draftImages.ready(conversation).map((i) => i.attachment);
      },
      sent: (conversation) => {
        for (const image of draftImages.ready(conversation)) if (image.src) attachmentCache.put(image.attachment, image.src);
        draftImages.clear(conversation);
      },
    };
  };
  /** Why the images cannot go with the agent chosen now (it may have changed since they were added). */
  const refused = (): string | null => {
    if (list().length === 0) return null;
    const a = admit();
    return a.ok ? null : a.reason;
  };
  return { list, notice, refused, add, remove, shown, upload };
}

/** The select's value for "No workspace": a slug never starts with `-`. */
const NONE = "-none";

/** The place `start` has no facts of its own: `{workspace}` and `{plugin}` only. */
const NO_FACTS: Readonly<Record<string, unknown>> = {};

export function StartForm(props: { frame: string | null; onCancel: () => void; onStarted: () => void }) {
  const [text, setText] = createSignal("");
  // The In select's choice, shown only outside any workspace (Home).
  const [picked, setPicked] = createSignal<string | null>(null);
  /** Where it starts: the frame's workspace when there is one, else the In select's choice. */
  const where = () => props.frame ?? picked();
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const pame = createStartChoice(where);
  const whereName = () => {
    const slug = where();
    return slug === null ? "outside any workspace" : `in ${workspaces.list.find((w) => w.slug === slug)?.name ?? slug}`;
  };
  const images = createStagedImages(() => {
    const v = pame.value();
    return v === null ? { ok: true } : admitImages(v);
  });
  const [dragging, setDragging] = createSignal(false);
  let box: HTMLTextAreaElement | undefined;
  // The message box takes the focus as the form opens, and again when asked while it is open
  // (layout.ts startNewConversation): a browser ignores `autofocus` on an element added after load.
  createEffect(() => {
    startFocus();
    box?.focus();
  });
  // dragenter and dragleave fire for each child crossed: a count says when the drag left the form.
  let depth = 0;
  const onDrag = (e: DragEvent, step: 1 | -1 | 0) => {
    if (!dragHasFiles(Array.from(e.dataTransfer?.types ?? []))) return;
    e.preventDefault();
    depth = Math.max(0, depth + step);
    setDragging(depth > 0);
  };
  const canStart = () => !busy() && images.refused() === null && (text().trim() !== "" || images.list().length > 0);
  const start = async (e: SubmitEvent) => {
    e.preventDefault();
    const message = text().trim();
    if (!canStart()) return;
    setBusy(true);
    setError(null);
    const workspace = where();
    const choice = pame.patch();
    try {
      const id = await startConversation(workspace, message, choice, images.upload());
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
      <div class={L.CONVO_HEAD}>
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
        data-dropping={dragging() ? "" : undefined}
        onSubmit={(e) => void start(e)}
        onDragEnter={(e) => { onDrag(e, 1); }}
        onDragOver={(e) => { onDrag(e, 0); }}
        onDragLeave={(e) => { onDrag(e, -1); }}
        onDrop={(e) => {
          if (!dragHasFiles(Array.from(e.dataTransfer?.types ?? []))) return;
          e.preventDefault();
          depth = 0;
          setDragging(false);
          images.add(Array.from(e.dataTransfer?.files ?? []), false);
        }}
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
        <label class={cx(L.LABEL, dragging() && I.DROPPING)}>
          Message
          <TextArea
            rows={4}
            placeholder="Ask or change anything…"
            value={text()}
            onInput={(v) => setText(v)}
            onPaste={(e: ClipboardEvent) => {
              if (!e.clipboardData) return;
              const pasted = pastedImages(e.clipboardData);
              if (pasted.length === 0) return;
              e.preventDefault();
              images.add(pasted, true);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
                e.preventDefault();
                e.currentTarget.form?.requestSubmit();
              }
            }}
            ref={box}
          />
        </label>
        <Show when={dragging()}><p class={I.DROP_HINT} aria-hidden="true">{WORDS.dropHint}</p></Show>
        <Show when={images.refused() ?? images.notice()}>{(m) => <p class={I.NOTICE} role="alert" data-image-notice>{m()}</p>}</Show>
        <Show when={pame.value()}>{(v) => <DemoStrip provider={v().provider} />}</Show>
        <Show when={error()}>{(m) => <p class="text-xs text-bad-text" role="alert">{m()}</p>}</Show>
        <div class={L.FORM_ROW}>
          <WandButton workspace={where()} place="start" context={NO_FACTS} owner={null} onStarted={() => { props.onStarted(); }} />
          <Chip
            icon="paperclip"
            aria-label="Attach"
            title="Attach an image"
            data-action="attach"
            onPress={() => { void pickFiles({ accept: IMAGE_TYPES, multiple: true }).then((files) => { images.add(files, false); }); }}
          />
          <span class="flex-1" />
          <Button size="large" emphasis="low" onPress={() => { props.onCancel(); }}>Cancel</Button>
          <Button size="large" tone="primary" type="submit" disabled={!canStart()}>Start</Button>
        </div>
      </form>
    </section>
  );
}
