# Screenshot

A camera in Papote's header. You select an area of Papote's window, draw on it with a pen,
shapes and text to point at what is wrong, and copy it to the clipboard to paste into a
conversation. In the desktop app on Windows it captures the whole screen and takes the key
system-wide (below, "In the desktop app").

## What it does in Papote

- Adds one header item, a camera labelled *Screenshot*, and one command, *Take a screenshot*, on
  **Alt+P**. The command is listed in Settings › Keyboard shortcuts, where you can rebind or
  clear the key like any other, and in the command palette (Ctrl K). It has no tab and no panel,
  and gives the agent nothing: the picture is for you to paste into a message.
- Click the camera, or press Alt+P. A dark veil covers the window. A press while a capture is
  already open does nothing.
- Drag across the part of the window you want. **Enter** takes the whole window; **Escape**
  gives up.
- The capture opens in a modal. Pick a tool, then a colour (red, yellow, green or blue, which
  applies to every tool):
  - *Pen* (the default): draw freehand.
  - *Rectangle*, *Ellipse*: drag from one corner to the opposite one; the outline follows the
    mouse while you drag. A drag too small to see adds nothing.
  - *Arrow*: drag from the tail to the head, which gets an arrowhead.
  - *Text*: click where the text goes and type. Enter, a click elsewhere or another tool keeps
    it; Escape throws it away (and does not close the modal); an empty text adds nothing. It is
    bold, with a halo so it reads on any background.
- *Undo* removes the last annotation, whatever its kind. *Cancel* (or Escape) throws the capture
  away. An annotation cannot be moved or edited once placed: undo it and draw it again.
- *OK* copies the image, with everything you drew in the order you drew it, to the clipboard as
  a PNG. Paste it into a conversation's message box.
- If the copy fails (no clipboard access, or the write is refused), the modal shows the error and
  keeps your drawing: press *OK* again or *Cancel*. Any other failure (the capture itself, a
  missing permission) closes the capture and shows a notification saying why.

The camera has no right-click *Capture an area*: it would do the same as a click.

## What it needs

Nothing to install: no program, no CLI, no service, no backend. The plugin is one view; Papote's
shell draws the veil and the modal (its `ui-capture` widget) and writes the clipboard. The
picture never reaches the plugin.

Adding it grants, in that workspace (`permissions`, each a `capability:` item):

| Permission | For | Large |
|---|---|---|
| `capture.window` | rebuilding Papote's window from the page | no |
| `capture.screen` | reading the screen under the mouse in the desktop app | yes |
| `clipboard.write` | putting the PNG on the clipboard | no |
| `globalKey` | Alt+P while Papote is not in front, in the desktop app | yes |

Copying needs a browser that can put an image on the clipboard.

## Files

None read or written, in the workspace or on the machine. No settings, no network, no secrets,
no agent tools.

## Getting started

1. Add the plugin from Settings › Marketplace; the camera appears in the header.
2. Click it (or press Alt+P) and drag over the area that shows the problem.
3. Circle what is wrong, press *OK*, and paste into a conversation.

## Limits

- In a browser, and in the desktop app on macOS and Linux, the capture is rebuilt from the page,
  not read off the screen. What the page does not hold is left blank: the inside of a frame from
  another origin, for example. Only Papote's window can be captured, not other windows or the
  desktop.
- Whatever Papote shows is in the picture: a secret you revealed, a token in an open file, a
  terminal's output. Papote blanks nothing.
- The veil and the modal come after the capture and are not in it.
- Capturing a large or busy page can hold the window for a moment; the veil comes once it is
  taken.

## In the desktop app

The desktop route (pieces 5 and 6 of the wiki's Screenshot plugin page) is built, but **it has not been tried in the running Tauri app** (a background Alt+P, Windows bringing the window to the front, the taken-key notification, a display scale other than 1). What follows is what the code does:

- On Windows, the veil shows the **whole screen the mouse is on**, and Enter takes the whole
  screen. On macOS and Linux it stays Papote's window, with a line saying so.
- Alt+P also works **while Papote is not in front**: the screen is captured first, then Papote
  comes to the front with the veil open on that picture. The key is held only while the
  workspace on screen has the plugin added; if another program holds it, a notification says so
  and the key works only while Papote is in front.

The manifest declares both (`capture.screen`, `globalKey`, `global: true` on the command). For
the system-wide key, the command's notice carries `{ source: "global", capture }`, the handle of
the picture already taken; the view passes it back as the widget's `handle`, in the same message
as `open`.

## Source

- `plugin.json`: the manifest. `shell.status` item `camera` (`area: "header"`, the view below)
  and `shell.command` `capture` (`keys: "Alt+P"`, `global: true`, `event: "capture"`: running
  it sends the plugin's views the notice `capture`, with no backend).
- `views/camera.ts`, bundled into `dist/views/camera.js`: draws a `ui-icon-button` and a
  `ui-capture` (how it opens, closes and passes the handle is explained in the file's header).
- `views/strings.ts`: the camera's words, through the SDK's `catalogue` (English only; another
  locale falls back to it).
- `test/camera.test.ts`, against the stand-in shell `test/fakeShell.ts`.

```sh
pnpm build      # bundles the view
pnpm typecheck
pnpm test       # vitest
```
