# UI guidelines › Responsive design

**Rule: a component adapts to the width it is given, not the window's.** A panel docked beside the conversation is narrow in a wide window. Part of [[UI component guidelines]].

| Use | For |
|---|---|
| Container queries (`@container name (width < 30rem)`) | every component, panel and page |
| Media queries | only the app shell's top-level layout, and preferences (`prefers-reduced-motion`, `prefers-color-scheme`) |

## Size classes

`compact` under 48rem, `regular` 48 to under 75rem, `wide` from 75rem. They are defined once in [breakpoints.ts](file:shell/src/styles/breakpoints.ts) (`BREAKPOINTS = { regular: 48, wide: 75 }`; `sizeClassOf(widthPx)`). Class lists use `regular:`, `wide:`, `max-regular:`, `max-wide:` (window) and the `@` forms (container). Plain CSS writes `bp(regular)` / `bp(wide)`, never a literal width. Other widths are arbitrary container values (`@max-[26rem]/name`).

## Rules

- Never hide functionality at a small width: move it (overflow menu **⋯**, a list, a row's detail).
- When focusable controls change place at a width, move their nodes in the DOM, never CSS `order`, so Tab follows what is seen. The top bar does so ([barLayout.ts](file:shell/src/ui/frame/barLayout.ts), [Topbar.tsx](file:shell/src/ui/frame/Topbar.tsx)): from regular width the workspace's tabs leave it for the tabs rail beside the page ([TabsRail.tsx](file:shell/src/ui/frame/TabsRail.tsx)) and Search is a field in its middle; under regular width the tabs are a row of the bar and Search an icon; under 44rem a second row holds Back and Forward, the plugins' items and Sign out as an icon button.
- The tabs rail's form follows the window too ([railForm.ts](file:shell/src/ui/frame/railForm.ts)): icon beside label from 90rem, icon over label under it, icons alone at any width once the person collapses it.
- Prefer fluid units (`rem`, `%`, `fr`, `minmax()`, `clamp()`, `flex-wrap`) and `--space-*` tokens; `min-inline-0` on flex children that hold text. A query changes structure, not a size.
- Name a container with `@container/<name>` in the class list (`@container/page` in [Layout.tsx](file:shell/src/ui/frame/Layout.tsx), `@container/dock` in [dock/look.ts](file:shell/src/ui/dock/look.ts)).

## Plugin views

A view reads its class from `init.size` and follows `onEnvironmentChange`; it never measures the window or gets pixels. The shell measures the view's container ([viewSize.ts](file:shell/src/ui/plugins/viewSize.ts), waiting 150 ms for the width to hold still) and [RemoteView.tsx](file:shell/src/ui/plugins/RemoteView.tsx) sends the new `size` to the view.
