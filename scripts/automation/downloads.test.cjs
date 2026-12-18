const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const { resolveDownloads, previewLink } = require("../../site/downloads.js");

const tag = "v12.30.1";
const fixture = {
  tag_name: tag, draft: false, prerelease: false,
  assets: [
    "SHA256SUMS.txt", "meldhop-android-" + tag + ".apk",
    ...["x64", "arm64"].flatMap(arch => [".zip", "-setup.exe"].map(ext =>
      "meldhop-windows-" + arch + "-" + tag + ext))
  ].map(name => ({ name, state: "uploaded", size: 42,
    browser_download_url: "https://github.com/AshishBytes/MeldHop/releases/download/" + tag + "/" + name }))
};

test("all six fallback anchors resolve to the appropriate release assets", () => {
  const links = resolveDownloads(fixture);
  const page = fs.readFileSync("site/index.html", "utf8");
  const keys = [...page.matchAll(/data-asset="([^"]+)" href="https:\/\/github.com\/AshishBytes\/MeldHop\/releases"/g)];
  assert.deepEqual(keys.map(m => m[1]).sort(), Object.keys(links).sort());
  assert.equal(new Set(Object.values(links)).size, 6);
  for (const arch of ["x64", "arm64"]) {
    assert.ok(links[arch + "-setup"].endsWith(arch + "-" + tag + "-setup.exe"));
    assert.ok(links[arch + "-zip"].endsWith(arch + "-" + tag + ".zip"));
  }
  assert.ok(links.apk.endsWith(".apk") && links.checksums.endsWith("SHA256SUMS.txt"));
});

test("keep GitHub fallback for partial metadata, wrong channels or unsafe URLs", () => {
  for (const bad of [{draft: true}, {prerelease: true}, {tag_name: "v12.30.1-rc.1"},
      {assets: []}, {assets: [...fixture.assets, fixture.assets[0]]},
      {assets: fixture.assets.map(a => ({...a, browser_download_url: "https://example.invalid"}))}]) {
    assert.throws(() => resolveDownloads({...fixture, ...bad}));
  }
});

test("prerelease link skips drafts and unsafe tags, with history fallback", () => {
  const preview = { ...fixture, prerelease: true, tag_name: "v0.3.0-beta" };
  const bad = [fixture, { ...preview, draft: true }, { ...preview, tag_name: "v1.0.0-rc.2/.." }];
  const base = "https://github.com/AshishBytes/MeldHop/releases";
  assert.equal(previewLink(bad), base);
  assert.equal(previewLink([...bad, preview]), base + "/tag/v0.3.0-beta");
});
