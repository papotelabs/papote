// TEMPORARY (dev builds only): finds what moves the work area off the tab the person chose when a
// conversation opens or starts. Each change of a workspace's tab in the address shows a toast
// naming the tab left, the tab reached and the code that moved it. Remove once the cause is fixed.

const OWNER = {};

/** The tab segment of a `/w/<ws>[/<tab>…]` path: "" for `/w/<ws>` alone, null outside a workspace. */
function tabOf(pathname: string): string | null {
  const m = /^\/w\/[^/?#]+(?:\/([^/?#]+))?/.exec(pathname);
  if (!m) return null;
  return m[1] ?? "";
}

/** A stack line without the `?t=…` query before its `:line` (the first `?` whose run to a `:digit` holds no colon). */
function dropQuery(line: string): string {
  let from = 0;
  for (;;) {
    const q = line.indexOf("?", from);
    if (q < 0) return line;
    const colon = line.indexOf(":", q);
    if (colon < 0) return line;
    const digit = line.codePointAt(colon + 1) ?? -1;
    if (digit >= 48 && digit <= 57) return line.slice(0, q) + line.slice(colon);
    from = colon + 1;
  }
}

/** The stack's lines from the shell's own files, less the router and this file. */
function callers(stack: string | undefined): string {
  return (stack ?? "")
    .split("\n")
    .slice(1)
    .map((l) => l.trim())
    .filter((l) => l.includes("/src/") && !l.includes("tabTrace") && !l.includes("/state/router"))
    .slice(0, 6)
    .map((l) => dropQuery(l.replace(/^at\s+/, "").replace(/https?:\/\/[^/]+\/src\//, "src/")))
    .join("\n");
}

export function traceTabMove(from: string, to: string, how: string): void {
  if (!import.meta.env.DEV) return;
  const a = tabOf(from);
  const b = tabOf(to);
  if (a === null || b === null || a === b) return;
  const where = callers(new Error("tab-trace").stack);
  const line = `[tab-trace] ${how}: "${a || "(first tab)"}" → "${b || "(first tab)"}"\n${from} → ${to}\n${where}`;
  console.warn(line);
  void import("./toasts").then(({ toasts }) => {
    toasts.pushApp(OWNER, "tab-trace", {
      title: `Tab moved (${how}): ${a || "(first tab)"} → ${b || "(first tab)"}`,
      detail: `${from} → ${to}\n${where || "(no caller in src/)"}`,
      tone: "warning",
    }, null);
  });
}
