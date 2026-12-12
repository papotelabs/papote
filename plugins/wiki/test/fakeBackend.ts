// A stand-in for the Wiki's backend in the views' tests: the handlers the views call, over pages
// kept in memory, with the rules the views rely on (a duplicate name refused, a page's file named
// from its folder and name, an unlisted page adopted or deleted). The real rules are the backend's
// and are tested by cargo; this only answers in the same shapes.

import type { DocRecord, Orphan, Source } from "../shared/types.ts";
import type { Handler } from "./fakeShell.ts";

function fileName(text: string): string {
  return (
    text
      .toLowerCase()
      .replace(/[^\p{L}\p{N}]+/gu, "-")
      .replace(/^-|-$/g, "") || "doc"
  );
}

export class FakeBackend {
  docs: DocRecord[] = [];
  orphans: Orphan[] = [];
  noFolder = false;
  /** When set, `list` fails with it. */
  failList: string | null = null;
  /** When set, `list` says it as the answer's `rewriteLinks`; left out otherwise. */
  rewriteLinks: boolean | undefined = undefined;
  /** When set, a `list` reads its answer at once but gives it only once this settles. */
  holdList: Promise<void> | null = null;
  /** The queries `search` was asked, in order. */
  searched: string[] = [];
  private next = 1;

  add(name: string, fields: Partial<DocRecord> = {}): DocRecord {
    const id = fields.id ?? `id-${this.next++}`;
    const dir = fields.dir ?? "";
    const doc: DocRecord = {
      id,
      name,
      description: fields.description ?? "",
      dir,
      sources: fields.sources ?? [],
      page: `.papote/wiki/${dir === "" ? "" : `${dir.split("/").map(fileName).join("/")}/`}${fileName(name)}.md`,
      written: (fields.documentation ?? "") !== "",
      documentation: fields.documentation ?? "",
    };
    this.docs.push(doc);
    return doc;
  }

  private find(id: unknown): DocRecord {
    const doc = this.docs.find((d) => d.id === id);
    if (!doc) throw new Error(`no doc has id ${String(id)}`);
    return doc;
  }

  private refuseTaken(name: string, except?: string): void {
    const taken = this.docs.find((d) => d.id !== except && d.name.trim().toLowerCase() === name.trim().toLowerCase());
    if (taken) throw new Error(`another page is already named "${taken.name}"`);
  }

  handlers(): Record<string, Handler> {
    const summary = (d: DocRecord) => ({ id: d.id, name: d.name, description: d.description, dir: d.dir, sources: d.sources, page: d.page, written: d.written });
    return {
      list: async () => {
        if (this.failList) throw new Error(this.failList);
        if (this.noFolder) return { state: "no-folder" };
        const answer = { state: "ok", folder: ".papote/wiki", file: ".papote/wiki.json", docs: this.docs.map(summary), orphans: [...this.orphans], ...(this.rewriteLinks === undefined ? {} : { rewriteLinks: this.rewriteLinks }) };
        await this.holdList;
        return answer;
      },
      get: (args) => this.find(args.id),
      create: (args) => {
        const name = String(args.name ?? "").trim();
        if (name === "") throw new Error("doc name must not be empty");
        this.refuseTaken(name);
        return this.add(name, { dir: String(args.dir ?? ""), description: String(args.description ?? "") });
      },
      update: (args) => {
        const doc = this.find(args.id);
        if (typeof args.name === "string") {
          this.refuseTaken(args.name, doc.id);
          doc.name = args.name.trim();
        }
        if (typeof args.description === "string") doc.description = args.description.trim();
        if (typeof args.dir === "string") doc.dir = args.dir;
        if (Array.isArray(args.sources)) {
          const sources = args.sources as Source[];
          const bad = sources.findIndex((s) => s.kind === "url" && !/^https?:\/\/[^/\s]/i.test(s.url));
          if (bad >= 0) throw new Error(`source ${bad + 1} (url) is not valid: a URL must start with http:// or https:// and name a host`);
          doc.sources = sources;
        }
        return doc;
      },
      delete: (args) => {
        const doc = this.find(args.id);
        this.docs = this.docs.filter((d) => d !== doc);
        return { deleted: doc.id };
      },
      adopt: (args) => {
        const orphan = this.orphans.find((o) => o.path === args.page);
        if (!orphan) throw new Error(`there is no page ${String(args.page)}`);
        this.orphans = this.orphans.filter((o) => o !== orphan);
        const dir = orphan.path.split("/").slice(1, -1).join("/");
        const doc = this.add(orphan.title, { dir });
        doc.page = orphan.page;
        return doc;
      },
      deleteOrphan: (args) => {
        const before = this.orphans.length;
        this.orphans = this.orphans.filter((o) => o.path !== args.page);
        if (this.orphans.length === before) throw new Error(`there is no page ${String(args.page)}`);
        return { deleted: args.page };
      },
      search: (args) => {
        this.searched.push(String(args.q ?? ""));
        const q = String(args.q ?? "").trim().toLowerCase();
        const hits = this.docs.filter((d) => d.name.toLowerCase().includes(q) || d.documentation.toLowerCase().includes(q));
        return { query: q, total: hits.length, hits: hits.map((d) => ({ id: d.id, name: d.name, dir: d.dir, field: d.name.toLowerCase().includes(q) ? "name" : "text", excerpt: d.description })) };
      },
    };
  }
}
