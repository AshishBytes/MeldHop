"use strict";

const repository = "AshishBytes/MeldHop";
const releases = "https://github.com/" + repository + "/releases";

function resolveDownloads(release) {
  const tag = release.tag_name;
  if (release.draft !== false || release.prerelease !== false ||
      !/^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(tag)) {
    throw new Error("Expected a stable release");
  }
  const names = {
    "x64-setup": "meldhop-windows-x64-" + tag + "-setup.exe",
    "x64-zip": "meldhop-windows-x64-" + tag + ".zip",
    "arm64-setup": "meldhop-windows-arm64-" + tag + "-setup.exe",
    "arm64-zip": "meldhop-windows-arm64-" + tag + ".zip",
    apk: "meldhop-android-" + tag + ".apk",
    checksums: "SHA256SUMS.txt"
  };
  const links = {};
  for (const [key, name] of Object.entries(names)) {
    const matches = release.assets.filter(asset => asset.name === name);
    const asset = matches[0];
    if (matches.length !== 1 || asset.state !== "uploaded" || !(asset.size > 0) ||
        asset.browser_download_url !== releases + "/download/" + tag + "/" + name) {
      throw new Error("Unavailable release asset");
    }
    links[key] = asset.browser_download_url;
  }
  return links;
}

function previewLink(records) {
  const preview = records.find(r => r.draft === false && r.prerelease === true &&
    /^v\d+\.\d+\.\d+-(?:alpha|beta|rc)(?:\.\d+)?$/.test(r.tag_name));
  return preview ? releases + "/tag/" + preview.tag_name : releases;
}

async function refreshDownloads() {
  const status = document.getElementById("release-status");
  const button = document.getElementById("refresh-releases");
  if (button.disabled) return;
  button.disabled = true;
  button.textContent = "Checking…";
  const notes = document.getElementById("release-notes");
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 8000);
  try {
    const response = await fetch("https://api.github.com/repos/" + repository + "/releases/latest",
      { credentials: "omit", cache: "no-store", signal: controller.signal });
    if (!response.ok) throw new Error("Release metadata unavailable");
    const release = await response.json();
    const links = resolveDownloads(release);
    for (const anchor of document.querySelectorAll("[data-asset]")) {
      anchor.href = links[anchor.dataset.asset] || releases;
    }
    notes.href = releases + "/tag/" + release.tag_name;
    status.textContent = "Latest stable release · " + release.tag_name + " · Windows and Android";
  } catch {
    for (const anchor of document.querySelectorAll("[data-asset]")) anchor.href = releases;
    notes.href = releases;
    status.textContent = "Direct downloads unavailable. Choose your file on GitHub Releases.";
  }
  try {
    const listing = await fetch("https://api.github.com/repos/" + repository + "/releases?per_page=100",
      { credentials: "omit", signal: controller.signal });
    if (listing.ok) document.getElementById("prereleases").href = previewLink(await listing.json());
  } catch {
    // The normal release history remains available with no script or no API access.
  } finally {
    clearTimeout(timer);
    button.disabled = false;
    button.textContent = "Check again";
  }
}

if (typeof module !== "undefined") module.exports = { resolveDownloads, previewLink };
if (typeof document !== "undefined") {
  document.getElementById("refresh-releases").addEventListener("click", refreshDownloads);
  refreshDownloads();
}
