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

// Workers Static Assets serves whole files. Safari probes a few bytes before
// it starts a film, then seeks with single byte ranges. Keep only one chunk
// in flight and stop reading as soon as the requested interval ends.
async function writeRange(source, destination, skip, remaining) {
  const writer = destination.getWriter();
  try {
    for await (const chunk of source) {
      if (chunk.byteLength <= skip) {
        skip -= chunk.byteLength;
        continue;
      }
      const part = chunk.subarray(skip, skip + remaining);
      await writer.write(part);
      skip = 0;
      remaining -= part.byteLength;
      if (!remaining) break;
    }
    await writer.close();
  } catch (error) {
    await writer.abort(error).catch(() => {});
  }
}

async function movie(request, assets, size) {
  const original = new Request(request);
  original.headers.delete("Range");
  original.headers.delete("If-Range");
  const file = await assets.fetch(original);
  if (file.status !== 200) return file;

  const headers = new Headers(file.headers);
  headers.set("Accept-Ranges", "bytes");

  const range = /^bytes=(\d*)-(\d*)$/i.exec(request.headers.get("Range") ?? "");
  const expected = request.headers.get("If-Range");
  if (request.method !== "GET" || !range || !(range[1] || range[2]) ||
      (expected && expected !== headers.get("ETag"))) {
    return new Response(file.body, { headers });
  }

  const start = range[1] ? Number(range[1]) : Math.max(0, size - Number(range[2]));
  const end = range[1] && range[2] ? Math.min(size - 1, Number(range[2])) : size - 1;
  if (start > end) {
    await file.body.cancel();
    return new Response(null, {
      status: 416,
      headers: { "Content-Range": "bytes */" + size, "Accept-Ranges": "bytes" },
    });
  }

  const length = end - start + 1;
  headers.set("Content-Range", `bytes ${start}-${end}/${size}`);
  headers.set("Content-Length", String(length));
  if (length === size) return new Response(file.body, { status: 206, headers });
  const stream = new FixedLengthStream(length);
  void writeRange(file.body, stream.writable, start, length);
  return new Response(stream.readable, { status: 206, headers });
}

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    const size = env?.MOVIE_BYTES?.[path];
    if (size) {
      return movie(request, env.ASSETS, size);
    }
    const suffix = installers.get(path);
    if (!suffix) return new Response("Not found", { status: 404 });
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response(null, { status: 405, headers: { Allow: "GET, HEAD" } });
    }
    return new Response(null, {
      status: 302,
      headers: {
        Location: await installer(suffix),
        "Cache-Control": "no-store",
      },
    });
  },
};
