// A stand-in for the Calendar's backend in the views' tests: its handlers over events in memory,
// checked as little as the views need; each change tells the views `changed`, as the backend does.

import type { CalendarEvent } from "../views/model.ts";
import type { FakeShell, Handler } from "./fakeShell.ts";

export class FakeBackend {
  events: CalendarEvent[];
  /** Set to make the next calls of a handler fail with this message. */
  failing: Partial<Record<"list" | "add" | "update" | "remove", string>> = {};
  problem: string | null = null;
  /** How many later events `list` says it left out. */
  more = 0;
  shell: FakeShell | null = null;
  private next = 1;

  constructor(events: CalendarEvent[] = []) {
    this.events = events;
  }

  private changed(): void {
    this.shell?.viewEvent("changed", { version: "v" });
  }

  private refuse(name: keyof FakeBackend["failing"]): void {
    const why = this.failing[name];
    if (why !== undefined) throw new Error(why);
  }

  handlers(): Record<string, Handler> {
    return {
      list: ({ from, to }) => {
        this.refuse("list");
        const inRange = this.events.filter((e) => (from === undefined || e.date >= String(from)) && (to === undefined || e.date <= String(to)));
        inRange.sort((a, b) => (a.date + (a.start ?? "")).localeCompare(b.date + (b.start ?? "")));
        return { events: this.problem ? [] : inRange, more: this.more, version: "v", problem: this.problem };
      },
      add: (args) => {
        this.refuse("add");
        const e = { id: `ev_${this.next++}`, ...args } as CalendarEvent;
        this.events.push(e);
        this.changed();
        return e;
      },
      update: ({ id, ...rest }) => {
        this.refuse("update");
        const at = this.events.findIndex((e) => e.id === id);
        const e = { id, ...rest } as CalendarEvent;
        this.events[at] = e;
        this.changed();
        return e;
      },
      remove: ({ id, occurrence }) => {
        this.refuse("remove");
        // With `occurrence`, only that day of a repeating event goes.
        this.events = this.events.filter((e) => e.id !== id || (occurrence !== undefined && e.date !== occurrence));
        this.changed();
        return {};
      },
    };
  }
}
