// A view's commands to `ui-terminal` (wiki: Terminal widget, "Commands"), run on the drawn widget.
// None writes to the session or the clipboard: the contract has no such command. `focus` moves the
// focus only as ui/lib/focusGate.ts allows; `find.open` never turns a regular expression on.

import { TERMINAL_COMMANDS } from "@papote/plugin";
import { viewMatchOptionsOf } from "../log/args";
import { zoomArgsOf } from "./input";
import type { TerminalApi } from "./TerminalWidget";

/** Runs a view's command on the widget; false for a name it does not take (`bad-command`). */
export function runCommand(api: TerminalApi | null, name: string, args: Record<string, unknown>, emit: (name: string, payload: unknown) => void): boolean {
  if (!(TERMINAL_COMMANDS as readonly string[]).includes(name)) return false;
  switch (name) {
    case "focus": api?.focus(); break;
    case "clear": api?.clear(); break;
    case "scroll":
      if (args.to === "top" || args.to === "bottom") api?.scroll(args.to);
      else emit("error", { code: "bad-args", message: "scroll: to is top or bottom." });
      break;
    case "select.all": api?.selectAll(); break;
    case "select.clear": api?.clearSelection(); break;
    case "zoom": {
      const z = zoomArgsOf(args);
      if (z) api?.zoom(z);
      else emit("error", { code: "bad-args", message: "zoom: give delta or reset." });
      break;
    }
    case "refit": api?.refit(); break;
    case "find.open":
      if (args.query !== undefined && typeof args.query !== "string") emit("error", { code: "bad-args", message: "find.open: query is a string." });
      else api?.openFind(typeof args.query === "string" ? args.query : undefined, viewMatchOptionsOf(args.options, typeof args.query === "string"));
      break;
    case "find.close": api?.closeFind(); break;
    case "find.next": api?.findGo(true); break;
    case "find.prev": api?.findGo(false); break;
  }
  return true;
}
