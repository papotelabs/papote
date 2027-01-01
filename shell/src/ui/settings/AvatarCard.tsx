// Settings › This workspace › Avatar: the workspace's avatar, large, and four actions that apply at
// once, apart from the page's Save: Choose image… (cut square, drawn at most 256 px, re-encoded in
// the shell: avatarImage.ts), New figure (another of the 8 × 5 figures and colourings), Make your
// own… (a dialog to arrange the tangram pieces: AvatarMaker.tsx, which saves on its own) and Use
// default (back to the workspace's initial, on the colouring the slug picks). Each sends one
// `settings.set { avatar }`; the result holds no avatar: the new one comes back as the topic's `set ["workspace","avatar"]` patch, which
// the preview reads, as do the other places the avatar shows (their `workspaces` patch).

import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceAvatar as AvatarChoice } from "@bindings/WorkspaceAvatar";
import { Show, createEffect, createSignal, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf, setSettings } from "../../state/client";
import { WorkspaceAvatar } from "../brand/Avatar";
import { avatarShown, differentFigure } from "../brand/avatarChoice";
import { avatarFromFile, type AvatarImageFailure } from "../brand/avatarImage";
import { Button, pickFiles } from "../lib";
import { AvatarMaker } from "./AvatarMaker";
import { makerDrafts } from "./avatarMakerKept";
import { MAKER_TEXT } from "./avatarMakerText";
import { CARD, WS_ACTIONS } from "./look";

/** The card's English, in one place until the shell has an i18n layer. */
const TEXT = {
  heading: "Avatar",
  hint: "Shown beside the workspace's name: in the switcher, on Home and in conversations.",
  chooseImage: "Choose image…",
  newFigure: "New figure",
  useDefault: "Use default",
  saving: "Saving…",
  derived: "The default: the workspace's initial, on colours Papote picked for it.",
  figure: "A figure you picked.",
  custom: "A figure you made.",
  image: "An image you picked.",
  failure: {
    unreadable: "That file could not be read as an image. Pick a PNG, JPEG or WebP picture.",
    "too-large": "That image stays over 256 KB even made smaller. Pick a simpler picture.",
  } satisfies Record<AvatarImageFailure, string>,
  refused: (message: string) => `The avatar was not changed: ${message}`,
} as const;

/** The files the picker offers; any image that decodes is re-encoded, so this only guides it. */
const ACCEPT = "image/png,image/jpeg,image/webp";

export function AvatarCard(props: { workspace: Workspace }) {
  const [pending, setPending] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [opened, setMaking] = createSignal(false);
  // The maker left open with a figure of its own comes back open (avatarMakerKept.ts).
  const making = () => opened() || makerDrafts.get(props.workspace.slug) !== null;
  const stored = () => props.workspace.avatar ?? null;

  // The page stays mounted when `?ws=` names another workspace: an error said about the previous
  // one is dropped, and the maker opened for it closes.
  createEffect(on(() => props.workspace.slug, () => { setError(null); setMaking(false); }, { defer: true }));

  /** Sends one avatar, the actions disabled meanwhile; a refusal shows the server's message. */
  const send = async (avatar: AvatarChoice | null) => {
    if (pending()) return;
    const slug = props.workspace.slug;
    setError(null);
    setPending(true);
    try {
      await setSettings(slug, { avatar });
    } catch (e) {
      // Switched to another workspace while the request ran: its answer is not about this page.
      if (props.workspace.slug === slug) setError(TEXT.refused(messageOf(e)));
    } finally {
      setPending(false);
    }
  };

  // The picker is open while the card stays enabled: a picker closed without a `cancel` event
  // (some webviews) would otherwise leave it disabled.
  const chooseImage = async () => {
    const [file] = await pickFiles({ accept: ACCEPT, multiple: false });
    if (!file || pending()) return;
    setError(null);
    setPending(true);
    const outcome = await avatarFromFile(file);
    setPending(false);
    if (typeof outcome === "string") setError(TEXT.failure[outcome]);
    else await send(outcome);
  };

  const newFigure = () => send({ kind: "figure", ...differentFigure(avatarShown(props.workspace.slug, stored()), Math.random) });

  const describe = () => {
    const avatar = stored();
    return avatar === null ? TEXT.derived : TEXT[avatar.kind];
  };

  return (
    <section class={CARD} id="workspace-avatar" aria-labelledby="avatar-h" aria-busy={pending() ? "true" : undefined}>
      <div>
        <h2 id="avatar-h">{TEXT.heading}</h2>
        <p class="text-xs text-muted">{TEXT.hint}</p>
      </div>
      <div class="flex flex-wrap items-center gap-4">
        <span data-avatar-preview="" data-avatar-kind={stored()?.kind ?? "default"}>
          <WorkspaceAvatar slug={props.workspace.slug} avatar={stored()} size={64} />
        </span>
        <div class="flex min-inline-0 flex-col gap-2">
          <p class="text-sm text-muted">{describe()}</p>
          <div class={WS_ACTIONS}>
            <Button disabled={pending()} data-action="choose-avatar-image" onPress={() => void chooseImage()}>
              {TEXT.chooseImage}
            </Button>
            <Button disabled={pending()} data-action="new-avatar-figure" onPress={() => void newFigure()}>
              {TEXT.newFigure}
            </Button>
            <Button
              disabled={pending()}
              aria-haspopup="dialog"
              data-action="make-avatar"
              onPress={() => { setError(null); setMaking(true); }}
            >
              {MAKER_TEXT.open}
            </Button>
            <Show when={stored() !== null}>
              <Button disabled={pending()} data-action="reset-avatar" onPress={() => void send(null)}>
                {TEXT.useDefault}
              </Button>
            </Show>
          </div>
        </div>
      </div>
      <Show when={error()}>
        {(m) => <><p class="text-xs text-bad-text" role="alert" data-save-error="">{m()}</p><InvestigateError surface="settings" area="Avatar" message={m()} /></>}
      </Show>
      <output class="block text-xs text-muted">{pending() ? TEXT.saving : ""}</output>
      <AvatarMaker open={making()} slug={props.workspace.slug} avatar={stored()} onClose={() => { setMaking(false); }} />
    </section>
  );
}
