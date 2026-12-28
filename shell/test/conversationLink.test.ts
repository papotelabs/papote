// @vitest-environment jsdom
// `conversation:` links (wiki: Automated notes, "Conversation links"): which are read
// (state/conversationLink.ts), where a message, a card's text and a `ui-markdown` with
// `wikiLinks` make a chip of one (state/linkText.ts, state/wikiLinks.ts), and the chip itself: its
// icon, words and tooltip, and its click to the entry address `/c/<id>[#m_<id>]`.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { conversationAddress, isConversationScheme, parseConversationLink } from "../src/state/conversationLink";
import { chipLink, linkScheme, splitLinks } from "../src/state/linkText";
import { documentMarkdown, messageMarkdown, type MdInline } from "../src/state/markdown";
import { navigate } from "../src/state/router";
import { wikiLinkOf } from "../src/state/wikiLinks";
import { LinkedText } from "../src/ui/links/LinkedText";

const ID = "c_01JF3Z8Q2N7R5T9V1X3B5D7F9H";
const MESSAGE = "m_01JF3Z8Q2N7R5T9V1X3B5D7F9J";

/** The inline nodes of a text's first paragraph. */
function inlinesOf(blocks: ReturnType<typeof documentMarkdown>): MdInline[] {
  const first = blocks[0];
  return first?.t === "p" ? first.children : [];
}

/** A paragraph as its texts and `<href|label>` chips. */
function shown(nodes: MdInline[]): string {
  return nodes.map((n) => {
    if (n.t === "text") return n.value;
    if (n.t === "wiki") return n.label === null ? `<${n.href}>` : `<${n.href}|${n.label}>`;
    return "?";
  }).join("");
}

describe("parseConversationLink", () => {
  it("reads an id, and a message after `#`", () => {
    expect(parseConversationLink(`conversation:${ID}`)).toEqual({ id: ID, message: null });
    expect(parseConversationLink(`conversation:${ID}#${MESSAGE}`)).toEqual({ id: ID, message: MESSAGE });
    expect(parseConversationLink("Conversation:c_1")).toEqual({ id: "c_1", message: null });
    expect(parseConversationLink(`conversation:c_${"a".repeat(64)}`)).not.toBeNull();
  });

  it("refuses what is not a conversation id, or not a message id after `#`", () => {
    const bad = [
      "conversation:", "conversation:c_", "conversation:01JF3Z8Q", "conversation:m_1", "conversation:C_1",
      "conversation:c_a-b", "conversation:c_a b", "conversation:c_1/x", "conversation:c_1?c=c_2", "conversation: c_1",
      "conversation://c_1", `conversation:c_${"a".repeat(65)}`,
      "conversation:c_1#", "conversation:c_1#top", "conversation:c_1#m_", "conversation:c_1#m_1#m_2", "conversation:c_1#m_a-b",
      `conversation:c_1#m_${"a".repeat(65)}`, "conversation:c_1\n", "conversations:c_1", "show:/w/dev", "c_1", "",
    ];
    for (const link of bad) expect(parseConversationLink(link), link).toBeNull();
  });

  it("tells the scheme whatever follows it, and leads to the entry address", () => {
    expect(isConversationScheme("conversation:nope")).toBe(true);
    expect(isConversationScheme("file:a.md")).toBe(false);
    expect(conversationAddress({ id: "c_1", message: null })).toBe("/c/c_1");
    expect(conversationAddress({ id: "c_1", message: "m_2" })).toBe("/c/c_1#m_2");
  });
});

describe("a conversation link in a text the shell draws", () => {
  it("is a chip when valid, and no plugin's scheme either way", () => {
    expect(chipLink(`conversation:${ID}`)).toBe(true);
    expect(chipLink("conversation:nope")).toBe(false);
    // Never asked of a plugin: `link.resolve` is not called for it.
    expect(linkScheme(`conversation:${ID}`)).toBeNull();
    expect(wikiLinkOf(`conversation:${ID}`, "wiki")).toBe(`conversation:${ID}`);
    expect(wikiLinkOf("conversation:nope", "wiki")).toBeNull();
  });

  it("is found in a message's or a card's text in its three forms, with its label", () => {
    expect(splitLinks(`See [[conversation:${ID}]], [[conversation:${ID}#${MESSAGE}|that answer]] and [the run](conversation:c_9).`)).toEqual([
      { t: "text", value: "See " },
      { t: "link", link: `conversation:${ID}`, label: null },
      { t: "text", value: ", " },
      { t: "link", link: `conversation:${ID}#${MESSAGE}`, label: "that answer" },
      { t: "text", value: " and " },
      { t: "link", link: "conversation:c_9", label: "the run" },
      { t: "text", value: "." },
    ]);
  });

  it("stays text when invalid, and in code", () => {
    const text = "[[conversation:nope]] [x](conversation:c_1#top) `[[conversation:c_1]]`";
    expect(splitLinks(text)).toEqual([{ t: "text", value: text }]);
  });

  it("is a chip in an agent's reply, in the bracket and the Markdown forms", () => {
    const nodes = inlinesOf(messageMarkdown("[[conversation:c_1]] [[conversation:c_1#m_2|there]] [the run](conversation:c_3) [[conversation:nope]] [x](conversation:nope)"));
    expect(shown(nodes)).toBe("<conversation:c_1> <conversation:c_1#m_2|there> <conversation:c_3|the run> [[conversation:nope]] x");
  });

  it("is a chip in a ui-markdown with wikiLinks, in the bracket and the Markdown forms", () => {
    const nodes = inlinesOf(documentMarkdown("[[conversation:c_1|the run]] [[conversation:nope]] [words](conversation:c_3) [x](conversation:nope)", 0, true));
    expect(shown(nodes)).toBe("<conversation:c_1|the run> [[conversation:nope]] <conversation:c_3|words> x");
    // Without `wikiLinks` the brackets stay text, and the Markdown form its words.
    expect(shown(inlinesOf(documentMarkdown("[[conversation:c_1]] [words](conversation:c_3)", 0, false)))).toBe("[[conversation:c_1]] words");
  });
});

describe("the chip of a conversation link", () => {
  let dispose: (() => void) | undefined;
  afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

  function draw(text: string): HTMLAnchorElement[] {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(LinkedText, { text }), host);
    return [...host.querySelectorAll<HTMLAnchorElement>('a[data-link-state="conversation"]')];
  }

  it("shows a conversation icon and its label, else Conversation, with the id as tooltip", () => {
    const [plain, labelled] = draw(`[[conversation:${ID}]] and [[conversation:c_2#m_7|the failed run]]`);
    expect(plain?.textContent).toBe("Conversation");
    expect(plain?.title).toBe(ID);
    expect(plain?.querySelector('[data-icon="message-square"]')).not.toBeNull();
    expect(plain?.getAttribute("href")).toBe(`/c/${ID}`);
    expect(labelled?.textContent).toBe("the failed run");
    expect(labelled?.title).toBe("c_2");
    expect(labelled?.getAttribute("href")).toBe("/c/c_2#m_7");
  });

  it("goes to /c/<id>, with the message as fragment, leaving the open conversation behind", () => {
    navigate("/w/dev/files?c=c_open", { replace: true });
    const [chip] = draw("[[conversation:c_2#m_7|the failed run]]");
    chip?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
    expect(window.location.pathname + window.location.search + window.location.hash).toBe("/c/c_2#m_7");
  });

  it("leaves a modified click to the browser", () => {
    navigate("/w/dev", { replace: true });
    const [chip] = draw("[[conversation:c_2]]");
    chip?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, ctrlKey: true }));
    expect(window.location.pathname).toBe("/w/dev");
  });

  it("draws an invalid link as its text", () => {
    expect(draw("[[conversation:nope]]")).toHaveLength(0);
    expect(document.body.textContent).toBe("[[conversation:nope]]");
  });
});
