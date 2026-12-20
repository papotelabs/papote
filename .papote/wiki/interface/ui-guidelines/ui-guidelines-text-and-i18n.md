# UI guidelines › Text and i18n

**Rule: no user-visible string is written in a component.** Labels, titles, placeholders, tooltips, `aria-label`s, empty states, errors and toasts all come from a catalogue, by key. Part of [[UI component guidelines]].

| Case | Rule |
|---|---|
| Plurals | A key with `.one` / `.other` forms, never `n === 1 ? "file" : "files"` |
| Values | Named `{placeholders}`, never concatenation (word order differs per language) |
| Dates, numbers, sizes | `Intl.DateTimeFormat`, `NumberFormat`, `RelativeTimeFormat`; never built by hand |
| Sorting | `localeCompare` or `Intl.Collator` |
| Layout | Text wraps or ellipsizes (translations run 30–50 % longer); logical CSS only (`margin-inline-start`, `inline-size`), never `left` / `right` |
| Directional icons | Arrows and chevrons take `MIRROR_RTL` ([look.ts](file:shell/src/ui/lib/look.ts)); a clock or a check does not |
| Text from data | A name or message from a plugin, file or model is shown as is; only the chrome around it is translated |

## How the shell does it

The shell has no language setting yet. Each area keeps a catalogue of English strings (the `*Strings.ts` files next to it, [editor/strings.ts](file:shell/src/editor/strings.ts)) and reads it through a short wrapper (`dmt` for dock menus, `tabt`, `mt`, `sx`…).

- [catalog.ts](file:shell/src/state/catalog.ts): `catalogue(table)` gives `t(key, values)`, `count(base, n, values)` and `around(key, slot, values)`; `fill`, `pluralForm`, `plural` and `listText` sit under it. They follow English rules.
- An element inside a sentence (link, command, badge) is drawn by `RichText` in [WithPart.tsx](file:shell/src/ui/settings/WithPart.tsx), from a `{key}` placeholder.
- Add each string to the area's catalogue, read it through the area's wrapper, never concatenate. A literal in a component is a defect.

## Plugin views

`init` carries `locale` ([locale.ts](file:shell/src/state/locale.ts): `navigator.language`, `en` by default, followed live). A view redraws when `onEnvironmentChange` reports `"locale"`. The toolkit gives it the words and the formatting: `catalogue`, `supported` and `fillerFor` in [i18n.ts](file:packages/plugin/src/view/i18n.ts) (keys, `{name}` placeholders, `.one` / `.other` plurals; an unknown locale becomes `en`) and the `Intl` formatters of [format.ts](file:packages/plugin/src/view/format.ts) (bytes, durations, ages, moments).
