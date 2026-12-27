// The Review screen's address follows the file it shows (`/w/<ws>/git/<path>?view=review&…`), so
// that a link to a file of the review is always another address than the one the screen is on: the
// shell drops a navigation to the address it already has, and a card's See diff pressed a second
// time, after the person moved to another file, would otherwise do nothing. The screen writes the
// address itself (`replace`, so Back skips these steps) and knows its own writes when they come
// back as the tab's context (`echoed`): it does not read the review again for them.

import { navigate } from "@papote/plugin/view";
import { pathSegments, reviewQuery, type ReviewTarget } from "./reviewModel.ts";

export class FollowedAddress {
  /** The paths written and not seen back yet, oldest first. */
  private readonly sent: string[] = [];

  /** Writes the file shown (`""`: none) into the address of the review of `target`. */
  write(target: ReviewTarget, path: string): void {
    this.sent.push(path);
    navigate({ path: pathSegments(path), query: reviewQuery(target), replace: true });
  }

  /**
   * Whether an address on `path` is one written here; `same`: it names the review the screen shows.
   * Any other address (a link, another review) forgets what was written: it is read.
   */
  echoed(same: boolean, path: string): boolean {
    const at = same ? this.sent.indexOf(path) : -1;
    this.sent.splice(0, at < 0 ? this.sent.length : at + 1);
    return at >= 0;
  }
}
