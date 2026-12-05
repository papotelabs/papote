// A task run again and again while the tab is shown: the next run starts `ms` after the last one
// ended, so two never overlap.

export class Poll {
  private timer: ReturnType<typeof setTimeout> | null = null;
  private readonly ms: number;
  private readonly run: () => Promise<void>;

  constructor(ms: number, run: () => Promise<void>) {
    this.ms = ms;
    this.run = run;
  }

  /** (Re)starts the wait for the next run. */
  start(): void {
    this.stop();
    this.timer = setTimeout(() => {
      this.timer = null;
      void this.run().finally(() => { this.start(); });
    }, this.ms);
  }

  stop(): void {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }
}
