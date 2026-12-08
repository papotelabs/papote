// A session that lives in the page (wiki: Terminal plugin, build order step 12): a scripted shell
// behind the same `TerminalWire` the core's `pty.*` reader (serverWire.ts) offers. It echoes what is
// typed, edits the line (Backspace, Ctrl C, Ctrl U), and answers a few commands, enough to see
// the widget's sizes, keys, colours and acks without a core. The harness and the tests use it;
// no plugin's terminal does (wire.ts).

import type { TerminalAttach, TerminalSink, TerminalStream, TerminalWire } from "./wire";

const ESC = "\x1b";
const PROMPT = `${ESC}[38;5;2mpapote${ESC}[0m:${ESC}[34m~${ESC}[0m$ `;
const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** The sixteen ANSI colours, named and drawn on their own ground and as text. */
function palette(): string {
  const names = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
  const row = (bright: boolean) =>
    names
      .map((n, i) => `${ESC}[${bright ? 90 + i : 30 + i}m${(bright ? "bright " : "") + n}${ESC}[0m`)
      .join("  ");
  const blocks = Array.from({ length: 16 }, (_, i) => `${ESC}[48;5;${i}m  ${ESC}[0m`).join("");
  return `${row(false)}\r\n${row(true)}\r\n${blocks}\r\n${ESC}[1mbold${ESC}[0m ${ESC}[3mitalic${ESC}[0m ${ESC}[4munderline${ESC}[0m ${ESC}[7minverse${ESC}[0m`;
}

const HELP = [
  "Commands of this fake shell:",
  "  help            this list",
  "  colors          the sixteen ANSI colours and styles",
  "  size            the size the widget sent",
  "  echo <text>     prints <text>",
  "  lines <n>       prints n numbered lines (at most 100000)",
  "  clear           clears the screen",
  "  mouse on|off    asks for the mouse (reporting) or lets it go",
  "  exit [code]     ends the session",
].join("\r\n");

export interface FakeWireOptions {
  /** Output painted as the snapshot before the first prompt. */
  banner?: string;
  /** Runs `fn` later: the wire answers asynchronously, as a socket does. Tests pass their own. */
  later?: (fn: () => void) => void;
}

/** What a test reads of a fake session after the fact. */
export interface FakeSession {
  readonly inputs: Uint8Array[];
  readonly sizes: { cols: number; rows: number }[];
  readonly acked: number;
  readonly sent: number;
  readonly attaches: TerminalAttach[];
}

export interface FakeWire extends TerminalWire {
  readonly session: FakeSession;
}

/** A wire to one scripted session. */
export function createFakeWire(options: FakeWireOptions = {}): FakeWire {
  const later = options.later ?? ((fn: () => void) => { setTimeout(fn, 0); });
  const session = { inputs: [] as Uint8Array[], sizes: [] as { cols: number; rows: number }[], acked: 0, sent: 0, attaches: [] as TerminalAttach[] };
  let size = { cols: 80, rows: 24 };
  let line = "";
  let ended = false;

  return {
    session,
    attach(request: TerminalAttach, sink: TerminalSink): Promise<TerminalStream> {
      session.attaches.push(request);
      size = { cols: request.cols, rows: request.rows };
      const holder = request.mode === "hold";
      const send = (text: string, snapshot = false) => {
        const data = encoder.encode(text);
        const seq = session.sent;
        // A snapshot is not output, as the core's: its `seq` is where live output continues.
        if (!snapshot) session.sent += data.length;
        later(() => { sink.data({ seq, data, snapshot }); });
      };
      const run = (command: string) => {
        const [name = "", ...rest] = command.trim().split(/\s+/);
        const arg = rest.join(" ");
        switch (name) {
          case "":
            return "";
          case "help":
            return `${HELP}\r\n`;
          case "colors":
            return `${palette()}\r\n`;
          case "size":
            return `${size.cols} × ${size.rows}\r\n`;
          case "echo":
            return `${arg}\r\n`;
          case "lines": {
            const n = Math.min(Math.max(Number.parseInt(arg, 10) || 0, 0), 100_000);
            return Array.from({ length: n }, (_, i) => `line ${i + 1}\r\n`).join("");
          }
          case "mouse":
            return arg === "off" ? `${ESC}[?1000l${ESC}[?1006lmouse reporting off\r\n` : `${ESC}[?1000h${ESC}[?1006hmouse reporting on\r\n`;
          case "clear":
            return `${ESC}[2J${ESC}[3J${ESC}[H`;
          case "exit": {
            ended = true;
            const code = Number.parseInt(arg, 10) || 0;
            later(() => { sink.state({ state: "ended", exitCode: code }); });
            return "logout\r\n";
          }
          default:
            return `${name}: command not found (try help)\r\n`;
        }
      };
      const backspace = () => {
        if (line === "") return;
        line = Array.from(line).slice(0, -1).join("");
        send("\b \b");
      };
      const typeChar = (ch: string) => {
        if (ch === "\r") {
          send(`\r\n${run(line)}`);
          line = "";
          if (!ended) send(PROMPT);
        } else if (ch === "\x7f" || ch === "\b") backspace();
        else if (ch === "\x03") {
          line = "";
          send(`^C\r\n${PROMPT}`);
        } else if (ch === "\x15") {
          send("\b \b".repeat(Array.from(line).length));
          line = "";
        } else if (ch >= " " && ch !== "\x7f") {
          line += ch;
          send(ch);
        }
        // Escape sequences (arrows, function keys) are taken and not echoed, as a line editor without history does.
      };
      const type = (text: string) => {
        for (const ch of text) {
          typeChar(ch);
          if (ended) return;
        }
      };
      const stream: TerminalStream = {
        attached: { stream: `fake-${session.attaches.length}`, holder, heldElsewhere: false, seq: session.sent, state: ended ? "ended" : "running", cols: size.cols, rows: size.rows },
        input(data) {
          if (!holder || ended) return;
          session.inputs.push(data);
          // eslint-disable-next-line no-control-regex -- strips the escape sequences a line editor ignores
          type(decoder.decode(data).replace(/\x1b(\[[0-9;?]*[ -/]*[@-~]|O.|.)/g, ""));
        },
        resize(cols, rows) {
          if (!holder) return;
          size = { cols, rows };
          session.sizes.push(size);
        },
        ack(seq) { session.acked = Math.max(session.acked, seq); },
        hold() { /* one widget per fake session: nothing to take */ },
        detach() { /* nothing held */ },
      };
      // The answer comes first, then the snapshot, then live output: the core's order.
      const answered = new Promise<TerminalStream>((resolve) => { later(() => { resolve(stream); }); });
      if (request.from === undefined) {
        send(`${ESC}c${options.banner ?? "Papote's fake terminal: no core, no process. Type help.\r\n"}`, true);
        later(() => { sink.replayed(); });
        if (!ended) send(PROMPT);
      }
      return answered;
    },
  };
}
