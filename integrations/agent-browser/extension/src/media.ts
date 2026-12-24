// Screenshots, PDFs and downloads.

import { send } from "./cdp.js";
import { evaluate, nodeBox, nodeOf } from "./page.js";
import { CmdError, fitScale, optBool, optInt, optStr, parseTarget, rec, reqStr, type Rec } from "./protocol.js";
import { def, sleep } from "./registry.js";
import { info } from "./tabs.js";

/** Chrome will not paint a capture taller than this, in CSS pixels. */
const MAX_CAPTURE = 16_384;

interface Clip {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

function num(v: unknown, fallback: number): number {
  return typeof v === "number" && Number.isFinite(v) ? v : fallback;
}

async function pageClip(tabId: number, full: boolean): Promise<Clip> {
  const m = await send(tabId, "Page.getLayoutMetrics");
  const vp = rec(m["cssVisualViewport"]);
  if (full) {
    const c = rec(m["cssContentSize"]);
    return { x: 0, y: 0, width: num(c["width"], 800), height: Math.min(num(c["height"], 600), MAX_CAPTURE) };
  }
  return { x: num(vp["pageX"], 0), y: num(vp["pageY"], 0), width: num(vp["clientWidth"], 800), height: num(vp["clientHeight"], 600) };
}

interface ShotOptions {
  readonly format: "png" | "jpeg";
  readonly full: boolean;
  readonly maxSide: number;
  readonly quality: number;
}

function shotOptions(p: Rec): ShotOptions {
  const format = optStr(p, "format") ?? "png";
  if (format !== "png" && format !== "jpeg") throw new CmdError("format is png or jpeg");
  return {
    format,
    full: optBool(p, "full_page") ?? false,
    maxSide: optInt(p, "max_side", 200, 8000) ?? 1600,
    quality: optInt(p, "quality", 1, 100) ?? 80,
  };
}

async function capture(tabId: number, o: ShotOptions, clip: Clip, beyond: boolean): Promise<{ data: string; scale: number }> {
  const dpr = num(await evaluate(tabId, "devicePixelRatio").catch(() => 1), 1);
  const scale = fitScale(clip.width, clip.height, dpr, o.maxSide);
  const r = await send(tabId, "Page.captureScreenshot", {
    format: o.format,
    ...(o.format === "jpeg" ? { quality: o.quality } : {}),
    clip: { ...clip, scale },
    captureBeyondViewport: beyond,
    fromSurface: true,
  }, 30_000).catch((e: unknown) => {
    throw new CmdError(`${e instanceof Error ? e.message : String(e)} (a tab in the background may not paint: tab_activate it first)`);
  });
  const data = r["data"];
  if (typeof data !== "string") throw new CmdError("the browser returned no image");
  return { data, scale: scale * dpr };
}

def("screenshot", true, async (p, ctx) => {
  const o = shotOptions(p);
  const target = parseTarget(p);
  const node = target === undefined ? undefined : await nodeOf(ctx.tabId, target);
  const clip = node === undefined ? await pageClip(ctx.tabId, o.full) : await nodeBox(ctx.tabId, node);
  if (clip.width < 1 || clip.height < 1) throw new CmdError("nothing to capture: the area is empty");
  const shot = await capture(ctx.tabId, o, clip, o.full || node !== undefined);
  return {
    image: { data: shot.data, mime: o.format === "png" ? "image/png" : "image/jpeg" },
    css: { x: Math.round(clip.x), y: Math.round(clip.y), width: Math.round(clip.width), height: Math.round(clip.height) },
    pixels_per_css_px: Math.round(shot.scale * 1000) / 1000,
    tab: await info(ctx.tabId),
  };
});

def("pdf", true, async (p, ctx) => {
  const r = await send(ctx.tabId, "Page.printToPDF", {
    printBackground: optBool(p, "background") ?? true,
    landscape: optBool(p, "landscape") ?? false,
    preferCSSPageSize: true,
  }, 120_000);
  const data = r["data"];
  if (typeof data !== "string") throw new CmdError("the browser returned no PDF");
  return { pdf: data, tab: await info(ctx.tabId) };
});

function item(d: chrome.downloads.DownloadItem): Record<string, unknown> {
  return {
    id: d.id,
    url: d.finalUrl || d.url,
    file: d.filename,
    state: d.state,
    bytes: d.bytesReceived,
    total: d.totalBytes,
    mime: d.mime,
    started: d.startTime,
    ...(d.endTime === undefined ? {} : { ended: d.endTime }),
    ...(d.error === undefined ? {} : { error: d.error }),
    ...(d.danger !== "safe" && d.danger !== "accepted" ? { danger: d.danger } : {}),
  };
}

def("downloads", false, async (p) => {
  const limit = optInt(p, "limit", 1, 500) ?? 20;
  const query = optStr(p, "query");
  const list = await chrome.downloads.search({ orderBy: ["-startTime"], limit, ...(query === undefined ? {} : { query: [query] }) });
  return { downloads: list.map(item) };
});

def("download", false, async (p) => {
  const url = reqStr(p, "url");
  const filename = optStr(p, "filename");
  if (filename !== undefined && (filename.startsWith("/") || filename.includes(".."))) {
    throw new CmdError("filename is relative to the Downloads folder, without ..");
  }
  const id = await chrome.downloads.download({ url, saveAs: false, conflictAction: "uniquify", ...(filename === undefined ? {} : { filename }) });
  return { id };
});

def("download_wait", false, async (p) => {
  const id = optInt(p, "id", 0, Number.MAX_SAFE_INTEGER);
  if (id === undefined) throw new CmdError("id is required");
  const timeout = optInt(p, "timeout_ms", 0, 3_600_000) ?? 120_000;
  const tries = Math.max(1, Math.ceil(timeout / 500));
  for (let i = 0; i < tries; i += 1) {
    const [d] = await chrome.downloads.search({ id });
    if (d === undefined) throw new CmdError(`no download ${id}`);
    if (d.state !== "in_progress") return { download: item(d) };
    await sleep(500);
  }
  throw new CmdError(`download ${id} still running after ${timeout} ms`);
});
