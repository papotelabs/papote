// How the Runner tab and the Quick start panel read the backend's `scripts`: when asked (`load`,
// `refresh`) and on the SDK `poller`'s timer (`pollDelay`: 2 s while a run is live, 30 s
// otherwise; paused while the view is hidden, read again when it is shown). A read that fails is
// told in a toast with the reason and Retry, once for the same failure and not at each poll (the
// toolkit's `ReadTeller`), unless the view shows it as a state of its own (`untold`: the tab's
// workspace with no folder).

import { ReadTeller, call, poller } from "@papote/plugin/view";
import { message } from "./errors.ts";
import { again } from "./failures.ts";
import { asListing, pollDelay, type Listing } from "./model.ts";
import type { Strings } from "./strings.ts";

export interface ReaderHooks {
  words(): Strings;
  /** The list as last read: how soon to read again. */
  listing(): Listing | null;
  /** A read ended: the list (`error` null), or why it was not read. */
  done(listing: Listing | null, error: string | null): void;
  /** A failure the view shows as a state of its own, so no toast tells it. */
  untold?(reason: string): boolean;
}

export interface Reader {
  start(): void;
  stop(): void;
  /** Reads soon, without waiting for it. */
  refresh(): void;
  /** Reads now and waits for `done`; `asked`: by the person (Retry), so the same failure is told again. */
  load(asked?: boolean): Promise<void>;
}

/** A reader of the scripts whose failures are told in the toast `toast`; `readOnStart`: `start` reads at once. */
export function scriptsReader(toast: string, hooks: ReaderHooks, readOnStart = false): Reader {
  const teller = new ReadTeller(toast);
  let asked = false;
  const end = (failure: string | null): void => {
    teller.end(failure, asked, again(hooks.words(), () => void load(true)));
    asked = false;
  };
  const poll = poller<Listing>({
    read: async () => {
      const got = asListing(await call<unknown>("scripts"));
      if (!got) throw new Error(hooks.words().t("quick.badAnswer"));
      return got;
    },
    onAnswer: (got) => {
      end(null);
      hooks.done(got, null);
    },
    onError: (e) => {
      const reason = message(e);
      end(hooks.untold?.(reason) ? null : hooks.words().t("scriptsProblem", { reason }));
      hooks.done(null, reason);
    },
    everyMs: () => pollDelay(hooks.listing()),
    readOnStart,
  });
  const load = (byPerson = false): Promise<void> => {
    asked = byPerson;
    return poll.now();
  };
  return { start: () => poll.start(), stop: () => poll.stop(), refresh: () => poll.refresh(), load };
}
