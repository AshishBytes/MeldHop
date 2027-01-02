"use strict";

// Each Pages project has its own path on a shared origin. Restrict both the
// cache and request handling to this project's public workspace files.
const root = new URL("./", self.location.href);
const cacheKey = "meldhop-web-" + root.pathname;
const assets = ["web.html", "web.js", "web.css", "workspace.js", "temporary.js", "transfer.js", "screen.js", "vendor/qrcode.js", "mark.svg", "fonts/Geist_400Regular.ttf", "fonts/Geist_600SemiBold.ttf"]
  .map(path => new URL(path, root).href);

self.addEventListener("install", event => {
  event.waitUntil(caches.open(cacheKey).then(cache =>
    cache.addAll(assets.map(url => new Request(url, {cache: "reload"})))));
});

self.addEventListener("activate", event => {
  event.waitUntil(self.clients.claim());
});

async function loadAsset(request) {
  const cache = await caches.open(cacheKey);
  let response;
  try {
    response = await fetch(request, {cache: "no-cache"});
  } catch (error) {
    const offline = await cache.match(request.url);
    if (offline) return offline;
    throw error;
  }
  if (response.ok && !response.redirected && response.type === "basic") {
    await cache.put(request.url, response.clone()).catch(() => {});
  }
  return response;
}

self.addEventListener("fetch", event => {
  const {request} = event;
  // Version checks must never report a cached page as the latest release.
  if (request.method === "GET" && request.cache !== "no-store" && assets.includes(request.url)) {
    event.respondWith(loadAsset(request));
  }
});
