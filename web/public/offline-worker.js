/* The build injects an immutable asset manifest; never serve this template directly. */
const manifest = "__STEALTH_OFFLINE_MANIFEST__";
const scope = self.registration.scope;
const prefix = "stealth-offline:" + encodeURIComponent(scope) + ":";
const cacheName = prefix + manifest.version;
const assets = new Map(Object.entries(manifest.assets).map(([path, sha]) => [new URL(path, scope).href, sha]));
const index = new URL("index.html", scope).href;

async function verifiedFetch(url, expected) {
  const response = await fetch(url, {cache: "reload", credentials: "same-origin", redirect: "error"});
  if (!response.ok || response.url !== url) throw new Error("Offline app asset unavailable: " + url);
  const bytes = await response.clone().arrayBuffer();
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  const actual = Array.from(new Uint8Array(hash), value => value.toString(16).padStart(2, "0")).join("");
  if (actual !== expected) throw new Error("Offline app asset version mismatch: " + url);
  return response;
}

self.addEventListener("install", event => {
  // Activate only after existing tabs release the old worker, so a new build
  // cannot take over a running compression or an in-memory result blob.
  event.waitUntil((async () => {
    const cache = await caches.open(cacheName);
    try {
      for (const [url, sha] of assets) await cache.put(url, await verifiedFetch(url, sha));
    } catch (error) {
      await caches.delete(cacheName);
      throw error;
    }
  })());
});

self.addEventListener("activate", event => {
  event.waitUntil((async () => {
    await Promise.all((await caches.keys())
      .filter(name => name.startsWith(prefix) && name !== cacheName)
      .map(name => caches.delete(name)));
    await self.clients.claim();
  })());
});

self.addEventListener("fetch", event => {
  if (event.request.method !== "GET") return;
  const requested = event.request.url;
  const url = event.request.mode === "navigate" && requested === scope ? index : requested;
  const expected = assets.get(url);
  // No arbitrary caching: leave files, blob URLs, and unknown URLs alone.
  if (!expected) return;
  event.respondWith((async () => {
    const saved = await caches.match(url, {cacheName});
    if (saved) return saved;
    // Storage eviction must not mix old JS with newer, incompatible WASM.
    try { return await verifiedFetch(url, expected); }
    catch { return Response.error(); }
  })());
});
