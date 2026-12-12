// What a plugin's view is called for a screen reader (wiki: Remote rendering, "Built: hosting a
// lent view"). "lent by" names another plugin than the one whose view is around it: a Dashboard
// panel of the Runner is "Runs, lent by Runner", the Dashboard's own panel is "Notes", and a
// tab, which is its plugin's own, is its title. A lent view framed by a labelled `ui-panel`
// gets no name of its own: the frame names it, and a second landmark of the same name is noise.
// Pure.

const TEXT = {
  lent: "{title}, lent by {plugin}",
} as const;

const say = (key: keyof typeof TEXT, values: Record<string, string>) =>
  TEXT[key].replace(/\{(\w+)\}/g, (all, name: string) => values[name] ?? all);

/** The plugin whose view it is. */
export interface Lender {
  id: string;
  name: string;
}

/** `title`, with "lent by" when the view is another plugin's than `host`, the one it is drawn in. */
export function lentLabel(title: string, lender: Lender, host: string): string {
  return lender.id === host ? title : say("lent", { title, plugin: lender.name });
}

/**
 * The region name of a view hosted in another view's `ui-slot`: none when a labelled `ui-panel`
 * of the host frames the slot (the frame is the region), else {@link lentLabel}.
 */
export function hostedViewLabel(title: string, lender: Lender, host: string, frame: { framed: boolean }): string | undefined {
  return frame.framed ? undefined : lentLabel(title, lender, host);
}
