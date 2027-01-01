// What the backend answers, as backend/src/handlers.rs and workflow_handlers.rs write it.

export const NOW = 1_700_000_000_000;

export const image = (over: Record<string, unknown> = {}) => ({
  id: "rabc1234-1", state: "done", seed: 42, ahead: null, startedAt: NOW - 3000, seconds: 2.5, error: null,
  file: { filename: "papote_00001_.png", subfolder: "" }, path: "C:\\Comfy\\ComfyUI\\output\\papote_00001_.png", ...over,
});

export const job = (over: Record<string, unknown> = {}) => ({
  id: "rabc1234", created: NOW - 5000, now: NOW, byAgent: true, title: "Logo ideas", workflow: "z-image-turbo", workflowName: "Z-Image Turbo",
  prompt: "a red fox in the snow", width: 1024, height: 1024, steps: 8, test: false, final: true, images: [image()], ...over,
});

export const UP = {
  comfy: { up: true, address: "127.0.0.1:8188", version: "0.50.0", vramTotal: 16 * 2 ** 30, vramFree: 12 * 2 ** 30 },
  run: null, queue: { running: 0, pending: 0 }, current: null, folder: null, found: "C:\\Comfy",
  command: "python_embeded\\python.exe -s ComfyUI\\main.py --windows-standalone-build --disable-auto-launch",
  startForAgents: true, startedOnce: false, version: "0.50.0", workflows: { on: 1, total: 2 },
};

export const DOWN = { ...UP, comfy: { up: false, address: "127.0.0.1:8188", why: "connection refused" }, queue: null };

export const workflow = (over: Record<string, unknown> = {}) => ({
  id: "z-image-turbo", name: "Z-Image Turbo · text to image", description: "A fast general model.", enabled: true, builtin: true, source: null, steps: 8,
  lastTest: null, kept: "cfg 1, steps 8", forModel: "z-image-turbo: Z-Image Turbo. Inputs: prompt (text, required).",
  inputs: [
    { name: "prompt", node: "4", field: "text", kind: "text", default: "", nodeClass: "CLIPTextEncode" },
    { name: "width", node: "6", field: "width", kind: "integer", default: 1024, nodeClass: "EmptySD3LatentImage" },
    { name: "seed", node: "7", field: "seed", kind: "integer", default: null, nodeClass: "KSampler" },
  ],
  problems: [], ...over,
});

export const custom = (over: Record<string, unknown> = {}) => workflow({ id: "sdxl", name: "SDXL", builtin: false, source: "sdxl.json", description: "", ...over });

export const list = (workflows = [workflow(), custom()], over: Record<string, unknown> = {}) => ({ workflows, max: 20, comfyUp: true, ...over });
