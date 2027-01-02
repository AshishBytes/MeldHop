"use strict";

// The existing encrypted data channel carries the offer and answer for a
// separate, one-way video connection. No camera, audio or input permissions.
const screenShare = (() => {
  let call, capture, key, opening = false;
  function stop(notify = true) {
    const id = key;
    key = null;
    const pc = call;
    call = null;
    pc?.close();
    capture?.getTracks().forEach(t => t.stop());
    capture = null;
    $("remote").srcObject = null;
    $("viewer").close();
    $("sharing").hidden = true;
    if (notify && id && online()) send({type:"screen",action:"stop",id});
  }
  function setup(id, sending) {
    key = id;
    const pc = call = new RTCPeerConnection({iceServers:[]});
    pc.onconnectionstatechange = () => {
      if (pc === call && ["disconnected","failed"].includes(pc.connectionState)) stop();
    };
    pc.ontrack = e => {
      if (pc !== call || sending || e.track.kind !== "video") return;
      $("remote").srcObject = new MediaStream([e.track]);
      $("viewScreen").hidden = false;
    };
    $("sharingStatus").textContent = sending ? "Sharing your screen" : "Receiving a shared screen";
    $("stopScreen").textContent = sending ? "Stop sharing" : "Stop viewing";
    $("viewScreen").hidden = true;
    $("sharing").hidden = false;
    return pc;
  }
  async function describeVideo(pc) {
    await pc.setLocalDescription();
    if (pc.iceGatheringState !== "complete") await new Promise(resolve => {
      const timeout = setTimeout(resolve,4500);
      pc.onicegatheringstatechange = () => {
        if (pc.iceGatheringState === "complete") { clearTimeout(timeout); resolve(); }
      };
    });
    if (call !== pc || !online()) return;
    const sdp = localSDP(pc.localDescription.sdp,true);
    send({type:"screen",action:pc.localDescription.type,id:key,sdp});
  }
  $("display").onclick = async () => {
    if (!online() || opening || call) return;
    const dc = channel;
    opening = true;
    try {
      const media = await navigator.mediaDevices.getDisplayMedia({video:true,audio:false});
      if (dc !== channel || !online() || call) { media.getTracks().forEach(t => t.stop()); return; }
      capture = media;
      const pc = setup(crypto.randomUUID(),true);
      const track = media.getVideoTracks()[0];
      track.onended = () => { if (call === pc) stop(); };
      pc.addTransceiver(track,{direction:"sendonly",streams:[media]});
      await describeVideo(pc);
    } catch { stop(); activity("Screen sharing did not start."); }
    finally { opening = false; }
  };
  $("stopScreen").onclick = () => stop();
  $("viewScreen").onclick = () => $("viewer").showModal();
  async function signal(msg) {
    if (typeof msg.id !== "string" || !/^[a-f0-9-]{36}$/.test(msg.id)) return;
    if (msg.action === "stop") { if (key === msg.id) stop(false); return; }
    try {
      if (msg.action === "offer") {
        if (call || opening) return send({type:"screen",action:"stop",id:msg.id});
        const sdp = localSDP(msg.sdp,true);
        const pc = setup(msg.id,false);
        await pc.setRemoteDescription({type:"offer",sdp});
        await describeVideo(pc);
      } else if (msg.action === "answer" && key === msg.id && capture) {
        await call.setRemoteDescription({type:"answer",sdp:localSDP(msg.sdp,true)});
      }
    } catch {
      if (key === msg.id) stop();
      activity("Screen sharing unavailable on this connection.");
    }
  }
  return {stop,signal};
})();
