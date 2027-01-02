// Settings › This workspace › Avatar › Make your own…: a dialog to arrange the seven tangram pieces
// into a figure of one's own (a `custom` avatar). It starts from the avatar shown now (its figure,
// or the made one; from an image or the default, the figure the slug picks). Beside the board: the
// figure at the sizes it is shown, the selected piece's turn and flip, the colouring, and the eight
// figures to start again from. Save centres the figure's box on the frame's centre, as the built-ins
// are, checks the server's rules, and sends one `settings.set { avatar }`; a refusal shows the
// server's message. Cancel, Escape or the close button discard it. Left open, the figure is kept
// and the dialog comes back with it (avatarMakerKept.ts, AvatarCard.tsx).
//
// No slot: a person's own face for their workspace is not a place for a plugin's content.

import type { AvatarPlace } from "@bindings/AvatarPlace";
import type { WorkspaceAvatar as AvatarChoice } from "@bindings/WorkspaceAvatar";
import { For, Show, createEffect, createMemo, createSignal, createUniqueId, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { createStore, reconcile } from "solid-js/store";
import { messageOf, setSettings } from "../../state/client";
import { CustomFigureAvatar, FigureAvatar } from "../brand/Avatar";
import { PARALLELOGRAM, centred, customAvatar, flipped, overlaps, placesOfFigure, rotated, startingFigure } from "../brand/avatarBoard";
import { AVATAR_COLOURING_CHOICES, AVATAR_FIGURE_CHOICES, type AvatarColouring, type AvatarFigure } from "../brand/avatarFace";
import type { AvatarSize } from "../brand/avatarLook";
import { FIGURES } from "../brand/tangramFigures";
import { Button, Dialog, IconButton, Segmented } from "../lib";
import { AvatarBoard } from "./AvatarBoard";
import { makerDrafts } from "./avatarMakerKept";
import { MAKER_BOARD_COL, MAKER_BODY, MAKER_FIGURE, MAKER_FOOT, MAKER_HINT, MAKER_NOTE, MAKER_PREVIEWS, MAKER_ROW, MAKER_SIDE } from "./avatarMakerLook";
import { MAKER_TEXT, pieceName } from "./avatarMakerText";

/** The sizes the avatar is shown at: the settings card, the switcher, a row. */
const PREVIEW_SIZES: readonly AvatarSize[] = [64, 32, 20];

const isColouring = (value: string): value is AvatarColouring => (AVATAR_COLOURING_CHOICES as readonly string[]).includes(value);

export interface AvatarMakerProps {
  open: boolean;
  slug: string;
  avatar: AvatarChoice | null;
  onClose: () => void;
}

export function AvatarMaker(props: AvatarMakerProps) {
  const [places, setPlaces] = createStore<AvatarPlace[]>([]);
  const [colouring, setColouring] = createSignal<AvatarColouring>("fig");
  const [selected, setSelected] = createSignal<number | null>(null);
  const [saving, setSaving] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  /** Where the figure was when the dialog opened, for Reset. */
  let start: AvatarPlace[] = [];
  const hintId = createUniqueId();

  const load = (next: readonly AvatarPlace[]) => {
    setPlaces(reconcile(next.map((p) => ({ ...p }))));
    setError(null);
  };

  /** The colouring the dialog opened with: a figure left as it started is not kept. */
  let startColouring: AvatarColouring = "fig";
  // Each opening starts again from the avatar shown then, or from the figure left in it, kept.
  createEffect(on(() => props.open, (open) => {
    if (!open) return;
    const first = startingFigure(props.slug, props.avatar);
    const kept = makerDrafts.get(props.slug);
    start = first.places;
    startColouring = first.colouring;
    load(kept?.places ?? first.places);
    setColouring(kept?.colouring ?? first.colouring);
    setSelected(null);
    setSaving(false);
  }));
  // Each move is kept, until saved or cancelled (avatarMakerKept.ts).
  createEffect(on(() => [JSON.stringify(places), colouring()] as const, ([figure, c]) => {
    if (!props.open || places.length !== 7) return;
    if (figure === JSON.stringify(start) && c === startColouring) makerDrafts.forget(props.slug);
    else makerDrafts.set(props.slug, { places: places.map((p) => ({ ...p })), colouring: c });
  }, { defer: true }));

  const setPlace = (index: number, place: AvatarPlace) => {
    setPlaces(index, place);
    setError(null);
  };

  /** The figure as it will be saved, centred: what the previews show. */
  const framed = createMemo(() => (places.length === 7 ? centred(places) : []));
  const overlap = createMemo(() => overlaps(places)[0] ?? null);
  const selectedText = () => { const i = selected(); return i === null ? MAKER_TEXT.noneSelected : MAKER_TEXT.selected(pieceName(i)); };

  const act = (change: (index: number, place: AvatarPlace) => AvatarPlace) => {
    const i = selected();
    const place = i === null ? undefined : places[i];
    if (i === null || !place) return;
    setPlace(i, change(i, place));
  };

  const startFrom = (figure: AvatarFigure) => {
    load(placesOfFigure(figure));
    setSelected(null);
  };

  const save = async () => {
    if (saving()) return;
    const avatar = customAvatar(places, colouring());
    if (typeof avatar === "string") {
      setError(MAKER_TEXT.problem[avatar]);
      return;
    }
    const slug = props.slug;
    setError(null);
    setSaving(true);
    try {
      await setSettings(slug, { avatar });
      makerDrafts.forget(slug);
      if (props.slug === slug) props.onClose();
    } catch (e) {
      if (props.slug === slug) setError(MAKER_TEXT.refused(messageOf(e)));
    } finally {
      setSaving(false);
    }
  };

  const close = () => {
    if (saving()) return;
    makerDrafts.forget(props.slug);
    props.onClose();
  };

  return (
    <Dialog open={props.open} title={MAKER_TEXT.title} size="wide" data-dialog="avatar-maker" onClose={close}>
      <p class="text-sm text-muted">{MAKER_TEXT.intro}</p>
      <div class={MAKER_BODY}>
        <div class={MAKER_BOARD_COL}>
          <AvatarBoard
            places={places}
            colouring={colouring()}
            selected={selected()}
            describedBy={hintId}
            onSelect={setSelected}
            onPlace={setPlace}
          />
          <p class={MAKER_NOTE} id={hintId}>{MAKER_TEXT.keys}</p>
          <output class={`block ${MAKER_HINT}`} data-avatar-overlap={overlap() ? "" : undefined}>
            <Show when={overlap()}>{(pair) => <>{MAKER_TEXT.overlap(pieceName(pair()[0]), pieceName(pair()[1]))}</>}</Show>
          </output>
        </div>
        <div class={MAKER_SIDE}>
          <section aria-labelledby={`${hintId}-preview`}>
            <h3 id={`${hintId}-preview`}>{MAKER_TEXT.preview}</h3>
            <div class={MAKER_PREVIEWS} data-avatar-maker-preview="">
              <For each={PREVIEW_SIZES}>
                {(size) => <CustomFigureAvatar colouring={colouring()} places={framed()} size={size} />}
              </For>
            </div>
          </section>
          <section aria-labelledby={`${hintId}-piece`}>
            <h3 id={`${hintId}-piece`}>{MAKER_TEXT.pieceTools}</h3>
            <div class={MAKER_ROW}>
              <IconButton icon="rotate-ccw" label={MAKER_TEXT.rotateLeft} disabled={selected() === null} data-action="rotate-piece-left" onPress={() => { act((i, p) => rotated(i, p, -45)); }} />
              <IconButton icon="rotate-cw" label={MAKER_TEXT.rotateRight} disabled={selected() === null} data-action="rotate-piece-right" onPress={() => { act((i, p) => rotated(i, p, 45)); }} />
              <IconButton icon="flip-horizontal-2" label={MAKER_TEXT.flip} disabled={selected() !== PARALLELOGRAM} data-action="flip-piece" onPress={() => { act(flipped); }} />
              <span class={MAKER_NOTE} data-selected-piece={selected() ?? undefined}>
                {selectedText()}
              </span>
            </div>
          </section>
          <section aria-labelledby={`${hintId}-colouring`}>
            <h3 id={`${hintId}-colouring`}>{MAKER_TEXT.colouring}</h3>
            <Segmented
              value={colouring()}
              aria-labelledby={`${hintId}-colouring`}
              options={AVATAR_COLOURING_CHOICES.map((c) => ({ value: c, label: MAKER_TEXT.colourings[c] }))}
              lead={(o) => (isColouring(o.value) ? <CustomFigureAvatar colouring={o.value} places={framed()} size={20} /> : null)}
              data-avatar-colouring=""
              onChange={(v) => { if (isColouring(v)) setColouring(v); }}
            />
          </section>
          <section aria-labelledby={`${hintId}-start`}>
            <h3 id={`${hintId}-start`}>{MAKER_TEXT.startFrom}</h3>
            <div class={MAKER_ROW}>
              <For each={AVATAR_FIGURE_CHOICES}>
                {(figure) => (
                  <Button
                    class={MAKER_FIGURE}
                    label={MAKER_TEXT.startFromFigure(FIGURES[figure]?.label ?? figure)}
                    title={MAKER_TEXT.startFromFigure(FIGURES[figure]?.label ?? figure)}
                    data-start-figure={figure}
                    onPress={() => { startFrom(figure); }}
                  >
                    <FigureAvatar face={{ figure, colouring: colouring() }} size={28} />
                  </Button>
                )}
              </For>
              <Button icon="undo-2" title={MAKER_TEXT.resetDetail} data-action="reset-avatar-maker" onPress={() => { load(start); setSelected(null); }}>
                {MAKER_TEXT.reset}
              </Button>
            </div>
          </section>
        </div>
      </div>
      <Show when={error()}>
        {(m) => <><p class="text-xs text-bad-text" role="alert" data-save-error="">{m()}</p><InvestigateError surface="settings" area="Avatar maker" message={m()} /></>}
      </Show>
      <div class={MAKER_FOOT}>
        <Button size="large" disabled={saving()} data-action="cancel-avatar-maker" onPress={close}>{MAKER_TEXT.cancel}</Button>
        <Button size="large" tone="primary" disabled={saving()} data-action="save-avatar-maker" onPress={() => void save()}>
          {saving() ? MAKER_TEXT.saving : MAKER_TEXT.save}
        </Button>
      </div>
    </Dialog>
  );
}
