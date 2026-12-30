// Package the existing frontend and one dependency-free ES module using
// Cloudflare Build Output v1. No frontend files outside dist are public.
import { createHash } from "node:crypto";
import { access, copyFile, cp, mkdir, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

const dist = join(import.meta.dirname, "../dist");
const output = join(import.meta.dirname, ".cloudflare/output/v1");
const worker = join(output, "workers/default");
const entry = "downloads.mjs";

await access(join(dist, "index.html"));
// A new cut gets a new private object key. Existing deployments keep
// pointing at the exact bytes they were built against, including on rollback.
const movies = {};
for (const name of (await readdir(join(dist, "showcase"))).sort()) {
  if (!name.endsWith(".mp4")) continue;
  const bytes = await readFile(join(dist, "showcase", name));
  const sha256 = createHash("sha256").update(bytes).digest("hex");
  movies["/showcase/" + name] = { size: bytes.length, sha256 };
}
await rm(output, { recursive: true, force: true });
await mkdir(join(worker, "bundle"), { recursive: true });
await cp(dist, join(worker, "assets"), {
  recursive: true,
  filter: source => !source.endsWith(".mp4"),
});
await copyFile(join(import.meta.dirname, "_headers"), join(worker, "assets/_headers"));
await copyFile(join(import.meta.dirname, entry), join(worker, "bundle", entry));
await writeFile(join(output, "config.json"), JSON.stringify({ buildContext: { isPreview: false } }));
await writeFile(join(worker, "worker.config.json"), JSON.stringify({
  name: "candlewick-site",
  compatibilityDate: "2026-12-30",
  domains: ["candlewick.gtio.work"],
  workersDev: false,
  previewUrls: false,
  assets: {},
  env: {
    FILMS: { type: "r2", name: "candlewick-site-films" },
    MOVIES: { type: "json", value: movies },
  },
  observability: {
    enabled: true,
    redactQueryString: true,
    traces: { enabled: true, headSamplingRate: 0.05 },
  },
  manifest: { type: "complete", mainModule: entry, modules: { [entry]: { type: "esm" } } },
}, null, 2));
