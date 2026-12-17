// The terminal widget over the fake wire, alone on a page (terminal-harness.html, dev only): a
// holder that echoes, a viewer, and one refused, with the theme switch, to look at sizes, keys
// and colours without a core. Not part of the built shell.

import { render } from "solid-js/web";
import { setThemeChoice, startTheme, themeMode } from "../state/theme";
import { Button } from "../ui/lib/Button";
import { ContextMenuHost } from "../ui/lib/ContextMenuHost";
import { startContextMenus } from "../ui/lib/contextMenuListener";
import "../styles/tailwind.css";
import { createFakeWire } from "./fakeWire";
import { TerminalWidget } from "./TerminalWidget";
import { unavailableWire } from "./wire";

startTheme();
startContextMenus();

const common = { cursorStyle: "block", cursorBlink: true, scrollback: 10_000, placeholder: "", locale: "en" } as const;
const log = (name: string, payload: unknown) => { console.info("[ui-terminal] %s", name, JSON.stringify(payload)); };

function Harness() {
  return (
    <main class="flex block-[100dvh] flex-col gap-3 bg-bg p-4 text-text" data-harness="terminal">
      <div class="flex items-center gap-2">
        <h1 class="m-0 flex-1 text-base font-semibold">ui-terminal over the fake wire</h1>
        <Button emphasis="low" onPress={() => { setThemeChoice(themeMode() === "dark" ? "light" : "dark"); }}>
          {themeMode() === "dark" ? "Light" : "Dark"}
        </Button>
      </div>
      <div class="grid min-block-0 flex-1 grid-cols-[2fr_1fr] gap-3 [&_.ui-terminal]:block-full [&_.ui-terminal]:min-block-0">
        <TerminalWidget {...common} wire={createFakeWire()} id="term-holder" session="t_1" label="Terminal: fake shell" cwd="shell" readOnly={false} fontSize={13} autoFocus emit={log} />
        <div class="grid min-block-0 grid-rows-2 gap-3">
          <TerminalWidget {...common} wire={createFakeWire({ banner: "A viewer: input and size are the holder's.\r\n" })} id="term-viewer" session="t_2" label="Terminal: viewer" readOnly fontSize={12} autoFocus={false} emit={log} />
          <TerminalWidget {...common} wire={unavailableWire("Refused: this is how the core's words show.")} id="term-refused" session="t_3" label="Terminal: refused" readOnly={false} fontSize={13} autoFocus={false} emit={log} />
        </div>
      </div>
      <ContextMenuHost />
    </main>
  );
}

const root = document.getElementById("root");
if (root) render(() => <Harness />, root);
