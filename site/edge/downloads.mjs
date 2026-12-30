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

export default {
  async fetch(request) {
    const suffix = installers.get(new URL(request.url).pathname);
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
