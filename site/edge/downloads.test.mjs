import assert from "node:assert/strict";
import test from "node:test";
import worker from "./downloads.mjs";

const releases = "https://github.com/gtoxlili/candlewick/releases";

function visit(path, method = "GET") {
  return worker.fetch(new Request("https://candlewick.gtio.work" + path, { method }));
}

test("direct links follow the current release and point at installers", async (t) => {
  let version = "0.8.28";
  t.mock.method(globalThis, "fetch", async (url, init) => {
    assert.equal(url, releases + "/latest");
    assert.equal(init.method, "HEAD");
    assert.equal(init.redirect, "manual");
    return Response.redirect(`${releases}/tag/v${version}`, 302);
  });
  for (const [platform, suffix] of [["macos", "aarch64.dmg"], ["windows", "x64-setup.exe"]]) {
    for (const method of ["GET", "HEAD"]) {
      const result = await visit("/download/" + platform + "?version=1.2.3", method);
      assert.equal(result.status, 302);
      assert.equal(result.headers.get("cache-control"), "no-store");
      assert.equal(result.headers.get("location"),
        `${releases}/download/v${version}/Candlewick_${version}_${suffix}`);
      assert.equal(result.body, null);
      version = "12.34.56";
    }
  }
});

test("an unrecognized tag, a different origin or an outage falls back to Releases", async (t) => {
  const pending = [
    Response.redirect(releases + "/tag/v1.3.0-beta", 302),
    Response.redirect("https://example.org/releases/tag/v1.2.3", 302),
    new Response(null, { status: 503 }),
    null,
  ];
  t.mock.method(globalThis, "fetch", async () => {
    const reply = pending.shift();
    if (!reply) throw new Error("offline");
    return reply;
  });
  const cases = pending.length;
  for (let i = 0; i < cases; i++) {
    const result = await visit("/download/windows");
    assert.equal(result.headers.get("location"), releases + "/latest");
  }
  assert.equal(pending.length, 0);
});

test("only known download paths and methods reach GitHub", async (t) => {
  const lookup = t.mock.method(globalThis, "fetch", () => {});
  for (const path of ["/missing", "/download", "/download/linux", "/download/macos/app"]) {
    assert.equal((await visit(path)).status, 404);
  }
  const result = await visit("/download/macos", "POST");
  assert.equal(result.status, 405);
  assert.equal(result.headers.get("allow"), "GET, HEAD");
  assert.equal(lookup.mock.callCount(), 0);
});

test("seek into a movie across chunk boundaries without reading the whole file", async (t) => {
  // Node has web streams but does not have workerd's fixed-length variant.
  globalThis.FixedLengthStream = class extends TransformStream {
    constructor(size) {
      let written = 0;
      super({
        transform(chunk, control) {
          written += chunk.byteLength;
          control.enqueue(chunk);
        },
        flush() { assert.equal(written, size); },
      });
    }
  };
  t.after(() => { delete globalThis.FixedLengthStream; });
  const path = "/showcase/sample.mp4";
  const sample = "abcdefghijklmnopqrstuvwxyz";
  let consumed;
  const env = {
    MOVIE_BYTES: { [path]: sample.length },
    ASSETS: {
      fetch(request) {
        assert(!request.headers.has("range"));
        consumed = 0;
        const body = new ReadableStream({
          pull(controller) {
            const next = sample.slice(consumed, consumed + 4);
            consumed += next.length;
            if (next) controller.enqueue(new TextEncoder().encode(next));
            else controller.close();
          },
        }, { highWaterMark: 0 });
        return new Response(body, { headers: { ETag: '"v1"', "Content-Type": "video/mp4" } });
      },
    },
  };
  const seek = (range, extra) => worker.fetch(
    new Request("https://candlewick.gtio.work" + path, { headers: { Range: range, ...extra } }),
    env,
  );
  for (const [range, start, end] of [
    ["0-1", 0, 1], ["3-9", 3, 9], ["18-", 18, 25], ["-6", 20, 25],
    ["7-100", 7, 25], ["0-", 0, 25], ["-100", 0, 25],
  ]) {
    const res = await seek("bytes=" + range);
    assert.equal(res.status, 206);
    assert.equal(res.headers.get("Accept-Ranges"), "bytes");
    assert.equal(res.headers.get("Content-Range"), "bytes " + start + "-" + end + "/26");
    assert.equal(Number(res.headers.get("Content-Length")), end + 1 - start);
    assert.equal(res.headers.get("Content-Type"), "video/mp4");
    assert.equal(await res.text(), sample.slice(start, end + 1));
    if (range === "0-1") assert.equal(consumed, 4);
  }
  for (const range of ["bytes=26-", "bytes=-0", "bytes=9-3"]) {
    const res = await seek(range);
    assert.equal(res.status, 416);
    assert.equal(res.headers.get("Content-Range"), "bytes */26");
    assert.equal(consumed, 0);
  }
  for (const [range, headers] of [
    ["bytes=6-9", { "If-Range": '"v0"' }],
    ["bytes=1-2,5-6"],
  ]) {
    const result = await seek(range, headers);
    assert.equal(result.status, 200);
    assert.equal(await result.text(), sample);
  }
});
