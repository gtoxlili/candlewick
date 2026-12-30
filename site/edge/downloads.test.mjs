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
