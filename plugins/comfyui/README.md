# ComfyUI plugin

Brings the ComfyUI running on this computer into Papote and lets any model, text-only ones included, make images with it. It talks only to `http://127.0.0.1:8188`, through ComfyUI's `/api` routes.

- **The ComfyUI tab** shows ComfyUI's own interface in a frame, unchanged, under a slim bar: the state, the address, the image being made and the queue, **Stop run**, VRAM, **Agent workflows**, **Reload** and **More** (**Stop ComfyUI**, **Change folder**). When ComfyUI is not running, the tab offers **Start ComfyUI** from its folder, **Change folder** and *Start it when an agent asks for an image*. The folder is never written into the plugin: it is read from a ComfyUI that answers (`/internal/folder_paths`) or chosen by the person, and Start runs only the launches the plugin knows for that folder (the portable `python_embeded`, then `.venv` and `venv`). Start and Stop go through Papote's runs from the tab, which acts for the person; Stop only ever stops the run Papote started.
- **Tools**: `generate`, `list_workflows`, `status` and `cancel`, in plain words. A tool waits at most 10 s for the image, then answers that it is still going; the model follows it with `status`. `cancel` stops only this plugin's own prompts, by their ids: the person's own work in ComfyUI's queue is never touched.
- **The image card** (`conversation.card` kind `image`) shows the image, its facts, **Open**, **Copy path**, **Show in folder** and **Make a variation**, and what the model received; while it is made, its state, the time and **Cancel**.
- **Agent workflows**: text to image only. Z-Image Turbo is built in; the person adds a workflow pasted from **Workflow › Export (API)** (the editor format is refused), names it, picks its inputs and defaults, tests it, turns it on or off.

Everything read from ComfyUI (answers, file names, workflow files) is treated as untrusted: image files are fetched only by name and subfolder through `/api/view`, with no separator, `..` or drive in them.

Its settings, workflows and the last 100 runs are kept in the plugin's `/data`. Build with `pnpm build` (the views with esbuild, the backend for `wasm32-wasip2`); test with `pnpm test` (vitest, then `cargo test` on `backend/`).
