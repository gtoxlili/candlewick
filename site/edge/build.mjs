// Package the existing frontend and one dependency-free ES module using
// Cloudflare Build Output v1. No frontend files outside dist are public.
import { access, copyFile, cp, mkdir, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

const dist = join(import.meta.dirname, "../dist");
const output = join(import.meta.dirname, ".cloudflare/output/v1");
const worker = join(output, "workers/default");
const entry = "downloads.mjs";

await access(join(dist, "index.html"));
await rm(output, { recursive: true, force: true });
await mkdir(join(worker, "bundle"), { recursive: true });
await cp(dist, join(worker, "assets"), { recursive: true });
await copyFile(join(import.meta.dirname, entry), join(worker, "bundle", entry));
await writeFile(join(output, "config.json"), JSON.stringify({ buildContext: { isPreview: false } }));
await writeFile(join(worker, "worker.config.json"), JSON.stringify({
  name: "candlewick-site",
  compatibilityDate: "2026-12-30",
  domains: ["candlewick.gtio.work"],
  workersDev: false,
  previewUrls: false,
  observability: {
    enabled: true,
    redactQueryString: true,
    traces: { enabled: true, headSamplingRate: 0.05 },
  },
  manifest: { type: "complete", mainModule: entry, modules: { [entry]: { type: "esm" } } },
}, null, 2));
