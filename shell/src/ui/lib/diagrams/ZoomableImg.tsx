// An image shown small in a page (a Markdown picture, a store screenshot) that opens large on a
// press or Enter/Space, in the lightbox with zoom, pan and fit (ImageViewer.tsx). An image inside a
// link keeps the link's click: it is not made a button, so the page never nests two controls.

import { Show, createSignal, splitProps, type JSX } from "solid-js";
import { diagramWords } from "./diagramStrings";
import { ImageLightbox } from "./ImageViewer";

type ImgProps = Omit<JSX.ImgHTMLAttributes<HTMLImageElement>, "src" | "alt" | "onError" | "onClick" | "onKeyDown">;

/** `onBroken`: the image could not be decoded. */
export function ZoomableImg(props: ImgProps & { src: string; alt: string; onBroken?: () => void }) {
  const [own, rest] = splitProps(props, ["src", "alt", "onBroken", "class"]);
  const [open, setOpen] = createSignal(false);
  const [inLink, setInLink] = createSignal(false);
  const name = () => (own.alt ? diagramWords.t("viewer.open", { name: own.alt }) : diagramWords.t("viewer.openUnnamed"));
  return (
    <>
      <img
        {...rest}
        ref={(el) => { queueMicrotask(() => { setInLink(el.closest("a") !== null); }); }}
        class={`${own.class ?? ""} ${inLink() ? "" : "cursor-zoom-in"}`}
        src={own.src}
        alt={own.alt}
        decoding="async"
        tabindex={inLink() ? undefined : 0}
        role={inLink() ? undefined : "button"}
        aria-label={inLink() ? undefined : name()}
        onError={() => { own.onBroken?.(); }}
        onClick={() => { if (!inLink()) setOpen(true); }}
        onKeyDown={(e) => {
          if (inLink() || (e.key !== "Enter" && e.key !== " ")) return;
          e.preventDefault();
          setOpen(true);
        }}
      />
      <Show when={open()}>
        <ImageLightbox src={own.src} label={own.alt || diagramWords.t("viewer.openUnnamed")} onClose={() => { setOpen(false); }} />
      </Show>
    </>
  );
}
