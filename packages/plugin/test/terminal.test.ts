import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, TERMINAL_COMMANDS, type TerminalLinkEvent, type TerminalPhase } from "../src/index";
import type { WorkerMessage } from "../src/protocol";
import { createView, type Port } from "../src/view/view";

function fakePort() {
  const posted: WorkerMessage[] = [];
  const port: Port = { postMessage: (message) => { posted.push(message); }, addEventListener: () => undefined };
  return { port, posted };
}

describe("ui-terminal", () => {
  it("is a component with the page's props and events, and no children", () => {
    expect(COMPONENTS["ui-terminal"]).toEqual({
      props: ["session", "label", "readOnly", "fontSize", "fontFamily", "cursorStyle", "cursorBlink", "scrollback", "bell", "copyOnSelect", "warnMultilinePaste", "links", "cwd", "toolbar", "placeholder", "autoFocus"],
      events: ["ready", "state", "title", "bell", "exit", "resize", "holder", "focus", "link", "selection", "find", "options", "error"],
      children: false,
    });
  });

  it("has no command that writes to the session or the clipboard", () => {
    expect(TERMINAL_COMMANDS).toEqual(["focus", "clear", "scroll", "find.open", "find.close", "find.next", "find.prev", "select.all", "select.clear", "zoom", "refit"]);
    for (const name of ["paste", "send", "write", "copy", "input", "type"]) {
      expect(TERMINAL_COMMANDS as readonly string[]).not.toContain(name);
    }
  });

  it("types its events and commands, and posts commands to the node", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    const term = v.el("ui-terminal", { session: "t_7", label: "Terminal: dev server", readOnly: true, cursorStyle: "bar", toolbar: ["find", "bottom"] }, [], {
      ready: (p) => { expectTypeOf(p).toEqualTypeOf<{ stream: string; holder: boolean; cols: number; rows: number; seq: number }>(); },
      state: (p) => { expectTypeOf(p.phase).toEqualTypeOf<TerminalPhase>(); },
      exit: (p) => { expectTypeOf(p.code).toEqualTypeOf<number | null>(); },
      link: (p) => { expectTypeOf(p).toEqualTypeOf<TerminalLinkEvent>(); },
      options: (p) => { expectTypeOf(p.fontSize).toEqualTypeOf<number>(); },
    });
    v.command(term, "zoom", { delta: 1 });
    v.command(term, "zoom", { reset: true });
    v.command(term, "scroll", { to: "bottom" });
    v.command(term, "refit");
    // @ts-expect-error -- no command writes to the session
    v.command(term, "write", { data: "rm -rf /\r" });
    // @ts-expect-error -- scroll goes to an end only
    v.command(term, "scroll", { to: 12 });
    expect(posted.map((m) => (m as { name: string }).name)).toEqual(["zoom", "zoom", "scroll", "refit", "write", "scroll"]);
  });
});
