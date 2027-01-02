"use strict";

// Two user-mediated descriptions instead of a signaling service. Only local
// host candidates are retained. There are no STUN or relay servers.
const $ = id => document.getElementById(id);
let peer, channel, timer, camera, incoming, outgoing;
const urls = new Set();
const statusText = text => { $("status").textContent = text; };
const activity = text => { $("activity").textContent = text; };
function acceptInvitationLink() {
  const fragment = location.hash.slice(1);
  if (!fragment) return;
  history.replaceState(null, "", location.pathname);
  if (!peer && fragment.startsWith("MH1.")) {
    $("invite").value = fragment;
    statusText("Invitation ready. Join only if you know the sender.");
    if (typeof navigate === "function") navigate("chat");
    $("invite").focus();
  }
}
acceptInvitationLink();
window.addEventListener("hashchange", acceptInvitationLink);

function localSDP(sdp, video = false) {
  if (sdp.length > 16384 || !/^v=0\r?\n/.test(sdp)) throw Error();
  const keep = [];
  const media = video ? /^m=video \d+ UDP\/TLS\/RTP\/SAVPF [0-9 ]+$/ : /^m=application \d+ UDP\/DTLS\/SCTP webrtc-datachannel$/;
  if ((sdp.match(/^m=/gm) || []).length !== 1) throw Error();
  for (const line of sdp.split(/\r?\n/)) {
    if (line.startsWith("m=") && !media.test(line)) throw Error();
    if (line.startsWith("a=candidate:")) {
      const [, , transport, , address, , , kind] = line.split(/\s+/);
      const local = /^(?:10\.|192\.168\.|172\.(?:1[6-9]|2\d|3[01])\.|169\.254\.)\d{1,3}(?:\.\d{1,3}){1,2}$/.test(address)
        || /^[a-z0-9-]+\.local$/i.test(address)
        || /^(?:fe80|f[cd][0-9a-f]{2}):[0-9a-f:]+$/i.test(address);
      if (!local || kind !== "host" || transport.toLowerCase() !== "udp") continue;
    }
    if (line.startsWith("c=")) keep.push("c=IN IP4 0.0.0.0");
    else if (line) keep.push(line);
  }
  if (!keep.some(line => line.startsWith("a=candidate:"))) throw Error();
  return keep.join("\r\n") + "\r\n";
}

function decode(value, type) {
  const code = value.trim().split("#").pop();
  const prefix = type === "offer" ? "MH1." : "MR1.";
  if (!code.startsWith(prefix) || code.length > 24000) throw Error();
  return { type, sdp: localSDP(atob(code.slice(4))) };
}

async function describe(pc) {
  await pc.setLocalDescription();
  if (pc.iceGatheringState !== "complete") {
    await new Promise(resolve => {
      const timeout = setTimeout(resolve, 4500);
      pc.onicegatheringstatechange = () => {
        if (pc.iceGatheringState === "complete") { clearTimeout(timeout); resolve(); }
      };
    });
  }
  if (peer !== pc) return;
  const offer = pc.localDescription.type === "offer";
  // A file URL can contain the desktop account name. Never put it in a code.
  const link = offer && location.protocol !== "file:";
  const prefix = link ? location.origin + location.pathname + "#" : "";
  const code = prefix + (offer ? "MH1." : "MR1.") + btoa(localSDP(pc.localDescription.sdp));
  $("start").hidden = true;
  $("exchange").hidden = false;
  $("finish").hidden = !offer;
  $("step").textContent = offer ? "Invite the other device" : "Return your reply code";
  $("how").textContent = offer
    ? "Scan this QR with the other device’s camera or send the link privately. After they join, enter their reply below."
    : "Copy this code back to the first tab, or use Scan reply there. Keep this page open.";
  $("outLabel").textContent = offer ? "Private invitation" : "Private reply";
  $("out").value = code;
  $("copy").textContent = link ? "Copy link" : offer ? "Copy code" : "Copy reply";
  if (offer && !link) $("how").textContent = "Paste this code in the other browser, then enter the reply below.";
  $("scan").hidden = !("BarcodeDetector" in window && navigator.mediaDevices);
  statusText("Waiting for the other browser. Codes expire in five minutes.");
  try {
    const qr = qrcode(0, "L");
    qr.addData(code);
    qr.make();
    const canvas = $("qr");
    const ctx = canvas.getContext("2d");
    const n = qr.getModuleCount();
    canvas.width = canvas.height = (n + 8) * 4;
    ctx.fillStyle = "white";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.fillStyle = "black";
    for (let x = 0; x < n; x++) for (let y = 0; y < n; y++) {
      if (qr.isDark(y, x)) ctx.fillRect((x + 4) * 4, (y + 4) * 4, 4, 4);
    }
    canvas.hidden = false;
  } catch { $("qr").hidden = true; }
}

function stopCamera() {
  camera?.getTracks().forEach(track => track.stop());
  camera = null;
  $("camera").srcObject = null;
  $("camera").hidden = true;
  $("scan").textContent = "Scan reply";
}

$("scan").onclick = async () => {
  if (camera) return stopCamera();
  const pc = peer;
  try {
    const detector = new BarcodeDetector({ formats: ["qr_code"] });
    const media = await navigator.mediaDevices.getUserMedia({video:{facingMode:"environment"}});
    if (pc !== peer || $("pair").hidden) { media.getTracks().forEach(t => t.stop()); return; }
    camera = media;
    const video = $("camera");
    video.srcObject = media;
    video.hidden = false;
    $("scan").textContent = "Stop camera";
    await video.play();
    while (camera === media) {
      const result = (await detector.detect(video)).find(item => item.rawValue.startsWith("MR1."));
      if (result && camera === media) {
        $("reply").value = result.rawValue;
        stopCamera();
        statusText("Reply scanned. Press Connect to continue.");
        return;
      }
      await new Promise(resolve => setTimeout(resolve, 180));
    }
  } catch { stopCamera(); statusText("Camera unavailable. Paste the reply instead."); }
};

$("copy").onclick = async () => {
  try { await navigator.clipboard.writeText($("out").value); $("copy").textContent = "Copied"; }
  catch { $("out").select(); statusText("Copy the selected code and share it privately."); }
};

function disconnect(reason) {
  clearTimeout(timer);
  stopCamera();
  const pc = peer;
  const discarded = resetTransfers();
  screenShare.stop();
  peer = channel = null;
  pc?.close();
  $("start").hidden = false;
  $("exchange").hidden = $("workspace").hidden = true;
  $("pair").hidden = false;
  $("invite").value = $("out").value = $("reply").value = $("message").value = "";
  $("timeline").replaceChildren();
  $("find").value = "";
  $("find").hidden = true;
  $("offer").hidden = $("progress").hidden = true;
  $("send").disabled = false;
  $("create").disabled = $("join").querySelector("button").disabled = false;
  $("clear").click();
  urls.forEach(url => URL.revokeObjectURL(url));
  urls.clear();
  disk.clear(discarded);
  clearSession();
  statusText(reason);
  activity("");
}

function ended(pc) {
  if (peer !== pc) return;
  if (linked) {
    resetTransfers();
    screenShare.stop();
    channel = null;
    $("send").disabled = true;
    $("offer").hidden = $("progress").hidden = true;
    $("leave").textContent = "Clear session";
    navigate(page, false);
    activity("Transfer stopped. Any unfinished items are unconfirmed.");
  } else disconnect("Connection failed. Check that both devices are on the same Wi-Fi and try again.");
}

function attach(pc, dc) {
  if (peer !== pc || channel || dc.label !== "meldhop-2") {
    dc.close();
    if (peer === pc && !channel) disconnect("Version mismatch. Reload both pages and create a new invitation.");
    return;
  }
  channel = dc;
  dc.binaryType = "arraybuffer";
  dc.onopen = () => {
    if (peer !== pc || channel !== dc) return;
    clearTimeout(timer);
    stopCamera();
    $("out").value = $("invite").value = $("reply").value = "";
    $("pair").hidden = true;
    $("workspace").hidden = false;
    $("leave").textContent = "Disconnect";
    connected();
  };
  dc.onclose = () => ended(pc);
  bindTransfer(dc);
}

async function begin(join) {
  if (peer) return;
  if (!window.isSecureContext) return statusText("Open MeldHop Web over HTTPS or use a downloaded copy to create invitations.");
  if (!window.RTCPeerConnection || !crypto.randomUUID) return statusText("This browser needs WebRTC support. Try a Wi-Fi link from the app.");
  let offer;
  if (join) {
    try { offer = decode($("invite").value, "offer"); }
    catch { statusText("Invalid invitation. Paste the full link from the other device."); return; }
  }
  $("create").disabled = $("join").querySelector("button").disabled = true;
  statusText("Looking for a local connection…");
  const pc = peer = new RTCPeerConnection({iceServers: []});
  timer = setTimeout(() => disconnect("Invitation expired. Create a new one."), 300000);
  pc.onconnectionstatechange = () => { if (pc.connectionState === "failed") ended(pc); };
  try {
    if (offer) {
      pc.ondatachannel = e => attach(pc, e.channel);
      await pc.setRemoteDescription(offer);
    } else attach(pc, pc.createDataChannel("meldhop-2"));
    await describe(pc);
  } catch { if (peer === pc) disconnect("Local connection unavailable. Check Wi-Fi and browser network permissions."); }
}

$("create").onclick = () => begin(false);
$("join").onsubmit = e => { e.preventDefault(); begin(true); };
$("finish").onsubmit = async e => {
  e.preventDefault();
  try {
    const answer = decode($("reply").value, "answer");
    stopCamera();
    await peer.setRemoteDescription(answer);
    if (!linked) statusText("Connecting directly…");
  } catch { statusText("Check the reply code. Use the reply from the device that joined."); }
};
$("cancel").onclick = () => disconnect("Invitation cancelled.");
$("leave").onclick = () => {
  if ((incoming || outgoing || urls.size) && !confirm("Clear this session and remove temporary downloads? Save any files you need first.")) return;
  disconnect("Session cleared.");
};
window.addEventListener("pagehide", () => disconnect(""));

const current = document.querySelector('meta[name="meldhop-version"]').content;
$("version").textContent = "Web v" + current;
if (location.protocol === "file:") {
  $("latest").textContent = "You’re using a downloaded copy. Open the hosted web app to check for updates.";
  $("check").hidden = true;
} else if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("./offline.js", {scope: "./web.html"})
    .then(() => navigator.serviceWorker.ready)
    .then(() => {
      $("offline").textContent = "Ready to reopen offline on this browser. Only the app files are cached.";
      $("offline").hidden = false;
    })
    .catch(() => {}); // Sharing also works in browsers with persistent storage disabled.
}
$("check").onclick = async () => {
  const button = $("check");
  button.disabled = true;
  $("latest").textContent = "Checking…";
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 8000);
  try {
    const res = await fetch("./web.html", {cache:"no-store", credentials:"omit", signal:controller.signal});
    if (!res.ok) throw Error();
    const doc = new DOMParser().parseFromString(await res.text(), "text/html");
    const latest = doc.querySelector('meta[name="meldhop-version"]').content;
    $("latest").textContent = latest === current ? "You are up to date (v" + current + ")." :
      "Web v" + latest + " is available. Save your files, disconnect and refresh this page.";
  } catch { $("latest").textContent = "Unable to check right now. Your sharing session is unchanged."; }
  finally { clearTimeout(timer); button.disabled = false; button.textContent = "Check again"; }
};
