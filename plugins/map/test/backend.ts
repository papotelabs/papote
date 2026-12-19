// A stand-in for the Map's backend in the views' tests: the places in memory, the handlers the
// views call, and the `places` event a change sends every view, as backend/src/plugin.rs does.

import type { Place } from "../shared/types.ts";
import type { FakeShell, Handler } from "./fakeShell.ts";

export class FakeBackend {
  places: Place[];
  /** Set to make the next change fail with this message. */
  refuse: string | null = null;
  private next = 1;
  shell: FakeShell | null = null;

  constructor(places: Place[] = []) {
    this.places = places.map((p) => ({ ...p }));
  }

  private changed(): void {
    this.shell?.viewEvent("places", {});
  }

  private check(): void {
    const why = this.refuse;
    if (why !== null) {
      this.refuse = null;
      throw new Error(why);
    }
  }

  handlers(): Record<string, Handler> {
    return {
      places: () => ({ file: ".papote/map/places.json", places: this.places.map((p) => ({ ...p })) }),
      image: () => ({ mime: "image/svg+xml", data: "PHN2Zy8+" }),
      add: (args) => {
        this.check();
        const place = { id: `p_${this.next++}`, name: String(args.name), note: String(args.note ?? ""), lat: Number(args.lat), lon: Number(args.lon) };
        this.places.push(place);
        this.changed();
        return place;
      },
      update: (args) => {
        this.check();
        const place = this.places.find((p) => p.id === args.id);
        if (!place) throw new Error(`No place has the id ${String(args.id)}`);
        Object.assign(place, { name: args.name, note: args.note, lat: args.lat, lon: args.lon });
        this.changed();
        return { ...place };
      },
      remove: (args) => {
        this.check();
        const at = this.places.findIndex((p) => p.id === args.id);
        const [gone] = this.places.splice(at, 1);
        this.changed();
        return gone;
      },
    };
  }
}
