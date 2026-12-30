const releases = "https://github.com/gtoxlili/candlewick/releases";
const latest = releases + "/latest";
const installers = new Map([
  ["/download/macos", "aarch64.dmg"],
  ["/download/windows", "x64-setup.exe"],
]);

// The release workflow publishes both installers together. Resolve the tag
// on demand, leaving the binaries and their signatures on GitHub.
async function installer(suffix) {
  try {
    const response = await fetch(latest, {
      method: "HEAD",
      redirect: "manual",
      signal: AbortSignal.timeout(3500),
    });
    const location = response.headers.get("location") ?? "";
    const prefix = releases + "/tag/v";
    if (response.status === 302 && location.startsWith(prefix)) {
      const version = location.slice(prefix.length);
      if (/^\d+\.\d+\.\d+$/.test(version)) {
        return `${releases}/download/v${version}/Candlewick_${version}_${suffix}`;
      }
    }
  } catch {
    // Keep the official release page reachable if the lookup timed out.
  }
  return latest;
}

// Ask R2 for just the requested interval. Passing its stream straight through
// keeps the cost of a seek independent of the distance into the film.
async function movie(request, bucket, { size, sha256 }) {
  const etag = '"' + sha256 + '"';
  const headers = new Headers({
    "Accept-Ranges": "bytes",
    "Content-Type": "video/mp4",
    "Cache-Control": "public, no-transform, max-age=0, must-revalidate",
    "X-Content-Type-Options": "nosniff",
    ETag: etag,
  });
  if (request.headers.get("If-None-Match") === etag) {
    return new Response(null, { status: 304, headers });
  }

  const range = /^bytes=(\d*)-(\d*)$/i.exec(request.headers.get("Range") ?? "");
  const expected = request.headers.get("If-Range");
  let interval;
  if (request.method === "GET" && range && (range[1] || range[2]) &&
      (!expected || expected === etag)) {
    const start = range[1] ? Number(range[1]) : Math.max(0, size - Number(range[2]));
    const end = range[1] && range[2] ? Math.min(size - 1, Number(range[2])) : size - 1;
    if (start > end) {
      headers.set("Content-Range", "bytes */" + size);
      return new Response(null, { status: 416, headers });
    }
    interval = { offset: start, length: end - start + 1 };
    headers.set("Content-Range", `bytes ${start}-${end}/${size}`);
  }

  const key = sha256 + ".mp4";
  const file = request.method === "HEAD"
    ? await bucket.head(key)
    : await bucket.get(key, interval ? { range: interval } : undefined);
  if (!file || file.size !== size) return new Response("Film unavailable", { status: 503 });
  headers.set("Content-Length", String(interval?.length ?? size));
  return new Response(file.body ?? null, { status: interval ? 206 : 200, headers });
}

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    const film = env?.MOVIES?.[path];
    const suffix = installers.get(path);
    if (!film && !suffix) return new Response("Not found", { status: 404 });
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response(null, { status: 405, headers: { Allow: "GET, HEAD" } });
    }
    if (film) return movie(request, env.FILMS, film);
    return new Response(null, {
      status: 302,
      headers: {
        Location: await installer(suffix),
        "Cache-Control": "no-store",
      },
    });
  },
};
