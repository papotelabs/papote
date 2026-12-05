// The wand of prepared conversations (wiki: Prepared conversations › The wand icon, variant C of
// the mockup): the stick in the text colour, a four-point star and two sparks filled with the
// logo's orange (`--logo-acc`, theme.css). The first icon of the set with a second colour: the
// orange is a class on those shapes, which wins over the `fill-none` and `stroke-current` they
// inherit from the line-icon class of the `<svg>`, so every other icon is drawn as before.

const ACCENT = "fill-(--logo-acc) stroke-(color:--logo-acc)";

export function WandGlyph() {
  return (
    <>
      <path d="M3.5 20.5 13 11" stroke-width="2.4" />
      <path class={ACCENT} d="M16.5 2.5 17.8 6.2 21.5 7.5 17.8 8.8 16.5 12.5 15.2 8.8 11.5 7.5 15.2 6.2Z" stroke-width="0.8" />
      <circle class={ACCENT} cx="7" cy="5" r="1.5" stroke-width="0" />
      <circle class={ACCENT} cx="20.5" cy="16.5" r="1.2" stroke-width="0" />
    </>
  );
}
