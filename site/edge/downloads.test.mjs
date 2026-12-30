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

const path = "/showcase/sample.mp4";
const sample = "abcdefghijklmnopqrstuvwxyz";
const sha256 = "a".repeat(64);

function player() {
  const reads = [];
  const env = {
    MOVIES: { [path]: { size: sample.length, sha256 } },
    FILMS: {
      head(key) {
        assert.equal(key, sha256 + ".mp4");
        return { size: sample.length };
      },
      get(key, { range } = {}) {
        reads.push(range);
        const body = range ? sample.slice(range.offset, range.offset + range.length) : sample;
        return { ...this.head(key), body };
      },
    },
  };
  const play = (headers = {}, method = "GET", url = path) => worker.fetch(
    new Request("https://candlewick.gtio.work" + url, { method, headers }), env,
  );
  return { env, reads, play };
}

test("a seek reads exactly one requested interval from storage", async () => {
  const { reads, play } = player();
  for (const [range, start, end] of [
    ["0-1", 0, 1], ["3-9", 3, 9], ["18-", 18, 25], ["-6", 20, 25],
    ["7-100", 7, 25], ["0-", 0, 25], ["-100", 0, 25],
  ]) {
    const res = await play({ Range: "bytes=" + range, "If-Range": `"${sha256}"` });
    assert.equal(res.status, 206);
    assert.equal(res.headers.get("Accept-Ranges"), "bytes");
    assert.equal(res.headers.get("Content-Range"), "bytes " + start + "-" + end + "/26");
    assert.equal(Number(res.headers.get("Content-Length")), end + 1 - start);
    assert.equal(res.headers.get("Content-Type"), "video/mp4");
    assert.equal(await res.text(), sample.slice(start, end + 1));
    assert.deepEqual(reads.splice(0), [{ offset: start, length: end + 1 - start }]);
  }
  for (const range of ["bytes=26-", "bytes=-0", "bytes=9-3"]) {
    const res = await play({ Range: range });
    assert.equal(res.status, 416);
    assert.equal(res.headers.get("Content-Range"), "bytes */26");
  }
  assert.deepEqual(reads, []);
});

test("a film URL revalidates against the deployed cut and ignores stale ranges", async () => {
  const { reads, play } = player();
  const head = await play({ Range: "bytes=2-3" }, "HEAD");
  assert.equal(head.status, 200);
  assert.equal(head.body, null);
  assert.equal(head.headers.get("Content-Length"), "26");
  assert.equal(head.headers.get("ETag"), `"${sha256}"`);
  const cached = await play({ "If-None-Match": head.headers.get("ETag") });
  assert.equal(cached.status, 304);
  assert.equal(cached.body, null);
  assert.deepEqual(reads, []);
  for (const headers of [
    {}, { Range: "bytes=6-9", "If-Range": '"old"' }, { Range: "bytes=1-2,5-6" },
  ]) {
    const result = await play(headers);
    assert.equal(result.status, 200);
    assert.equal(result.headers.has("Content-Range"), false);
    assert.equal(await result.text(), sample);
  }
  assert.deepEqual(reads, [undefined, undefined, undefined]);
});

test("only indexed films are readable and a missing or truncated cut fails closed", async () => {
  const { env, reads, play } = player();
  assert.equal((await play({}, "GET", "/showcase/" + sha256 + ".mp4")).status, 404);
  assert.equal((await play({}, "PUT")).status, 405);
  assert.deepEqual(reads, []);
  env.FILMS.get = () => null;
  assert.equal((await play()).status, 503);
  env.FILMS.get = () => ({ size: 1, body: "a" });
  assert.equal((await play()).status, 503);
});
