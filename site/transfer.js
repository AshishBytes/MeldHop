"use strict";

// Every tab owns its own private directory. Only opaque random identifiers
// become paths. A Web Lock keeps another tab's cleanup away from live files.
const disk = (() => {
  let session;
  const backingStores = new Set();
  async function open() {
    const root = await navigator.storage.getDirectory();
    const box = await root.getDirectoryHandle("meldhop-incoming", {create: true});
    const id = crypto.randomUUID();
    const lock = name => "meldhop-incoming/" + name;
    if (navigator.locks) {
      for await (const name of box.keys()) {
        if (!/^[a-f0-9-]{36}$/.test(name)) continue;
        await navigator.locks.request(lock(name), {ifAvailable:true}, async grant => {
          if (grant) await box.removeEntry(name, {recursive:true}).catch(() => {});
        });
      }
    }
    const release = await temporaryFiles.acquire(lock(id));
    try {
      const dir = await box.getDirectoryHandle(id, {create:true});
      return {dir, async remove() {
        try { await box.removeEntry(id, {recursive:true}); } finally { release?.(); }
      }};
    } catch (error) { release?.(); throw error; }
  }

  async function fileDestination(handle, remove) {
    let writer;
    try {
      writer = await handle.createWritable();
    } catch (error) { await remove?.(); throw error; }
    return {
      direct:!remove,
      write:block => writer.write(block),
      async abort() {
        await writer.abort().catch(() => {});
        await remove?.();
      },
      async commit() {
        await writer.close();
        return handle.getFile();
      }
    };
  }

  async function destination(job, saveAs) {
    if (saveAs) {
      const handle = await window.showSaveFilePicker({suggestedName:job.name});
      return fileDestination(handle);
    }
    if (!navigator.storage?.getDirectory || !window.FileSystemFileHandle?.prototype.createWritable) {
      return temporaryFiles.indexedDestination();
    }
    const active = session ||= open();
    let dir;
    try {
      ({dir} = await active);
    } catch (error) {
      if (session === active) session = null;
      if (error.name === "SecurityError" || error.name === "NotSupportedError") return temporaryFiles.indexedDestination();
      throw error;
    }
    const key = crypto.randomUUID();
    const handle = await dir.getFileHandle(key, {create:true});
    const remove = () => dir.removeEntry(key).catch(() => {});
    return fileDestination(handle, remove);
  }
  function retain(sink) {
    if (sink.release) backingStores.add(sink.release);
  }
  function clear(discarded) {
    for (const release of backingStores) release();
    backingStores.clear();
    const pending = session;
    session = null;
    if (pending) Promise.all([pending,discarded]).then(([s]) => s.remove()).catch(() => {});
  }
  return {destination, retain, clear};
})();

const frame = 16 * 1024, windowBytes = frame * 64;
const send = msg => channel.send(JSON.stringify(msg));
const sizeText = bytes => {
  let n = bytes, u = 0;
  while (n >= 1024 && u < 5) { n /= 1024; u++; }
  return (u ? n.toFixed(n >= 10 ? 1 : 2) : n) + " " + ["B","KiB","MiB","GiB","TiB","PiB"][u];
};

function progress() {
  const job = incoming?.accepted ? incoming : outgoing;
  $("progress").hidden = !job;
  if (job) $("progress").value = job.received / (job.size || 1);
  $("cancelTransfer").hidden = !job || !!job.committing || !!job.sent;
  $("cancelTransfer").textContent = incoming?.accepted ? "Stop receiving" : "Stop sending";
  $("meter").textContent = job ? sizeText(job.received) + " / " + sizeText(job.size) : "";
}

async function discard(job) {
  await job?.sink?.abort();
}

function resetTransfers() {
  const job = incoming;
  incoming = outgoing = null;
  $("offer").hidden = true;
  progress();
  return discard(job);
}

// Ordered data-channel messages are serialized through disk commits. Bound
// inbound work independently of the remote peer's credit implementation.
function bindTransfer(dc) {
  let queue = Promise.resolve(), waiting = 0;
  dc.onmessage = event => {
    if (channel !== dc) return;
    if (++waiting > 160) { dc.close(); return; }
    queue = queue.then(async () => {
      if (channel === dc) await receive(event.data);
    }).catch(() => dc.close()).finally(() => waiting--);
  };
}

async function acceptFile(direct) {
  const job = incoming;
  if (!job || job.opening || job.accepted) return;
  job.opening = true;
  try {
    job.sink = await disk.destination(job, direct);
    if (job !== incoming) return discard(job);
    job.accepted = true;
    $("offer").hidden = true;
    activity("Receiving " + job.name);
    progress();
    send({type:"accept", id:job.id});
  } catch (error) {
    if (job !== incoming || error.name === "AbortError") return;
    activity("Cannot write here. Check available storage and browser permissions." +
      (!direct && window.showSaveFilePicker ? " Try Save as." : ""));
  } finally { job.opening = false; }
}

function rejectFile() {
  if (!incoming || incoming.accepted) return;
  send({type:"declined",id:incoming.id});
  incoming = null;
  $("offer").hidden = true;
  activity("File declined.");
}
function stopReceiving(job, reason) {
  if (job !== incoming) return;
  discard(job);
  job.stopping = true;
  job.accepted = false;
  send({type:"stop", id:job.id});
  progress();
  activity(reason);
}

function finishSend(label) {
  const job = outgoing;
  entry(true, job.name, {kind:"file",size:job.size,state:label,file:job.files[0]});
  job.files.shift();
  offerNext(job.files);
}

async function receive(data) {
  if (data instanceof ArrayBuffer) {
    const job = incoming;
    if (job?.stopping) return;
    if (!job?.accepted || !data.byteLength || data.byteLength > frame ||
        job.received + data.byteLength > job.size) throw Error();
    job.parts.push(data);
    job.received += data.byteLength;
    if (job.received === job.size || job.received - job.written >= windowBytes / 4 || job.parts.length >= 16) {
      try {
        await job.sink.write(new Blob(job.parts));
      } catch {
        return stopReceiving(job, "Write failed. Free space or choose a different destination.");
      }
      if (job !== incoming || job.stopping) return;
      job.parts = [];
      job.written = job.received;
      progress();
      send({type:"credit", id:job.id, offset:job.written});
    }
    return;
  }
  if (typeof data !== "string" || data.length > 24000) throw Error();
  const msg = JSON.parse(data);
  if (msg.type === "message") {
    if (typeof msg.value !== "string" || msg.value.length > 3000) throw Error();
    entry(false, msg.value, {kind:msg.clipboard ? "clipboard" : "message"});
    return;
  }
  if (msg.type === "name") {
    if (typeof msg.value !== "string" || msg.value.length > 40) throw Error();
    setPeerName(msg.value);
    return;
  }
  if (msg.type === "screen") return screenShare.signal(msg);
  if (typeof msg.id !== "string" || !/^[a-z0-9-]{1,48}$/.test(msg.id)) throw Error();
  const job = incoming, tx = outgoing;
  if (msg.type === "offer") {
    if (job || !Number.isSafeInteger(msg.size) || msg.size < 0 ||
        typeof msg.name !== "string" || !msg.name || msg.name.length > 255) throw Error();
    incoming = {id:msg.id,name:msg.name.replace(/[/\\:\x00-\x1f\u202a-\u202e\u2066-\u2069]/g, "_"),
      size:msg.size,received:0,written:0,parts:[]};
    $("fileName").textContent = incoming.name + " · " + sizeText(incoming.size);
    $("offer").hidden = false;
    $("saveAs").hidden = !window.showSaveFilePicker;
    return;
  }
  if (msg.type === "abort") {
    if (job?.id !== msg.id) return;
    incoming = null;
    discard(job);
    $("offer").hidden = true;
    progress();
    if (!job.stopping) activity("The sender cancelled " + job.name);
    return;
  }
  if (msg.type === "end") {
    if (job?.id !== msg.id) throw Error();
    if (job.stopping) return;
    if (!job.accepted || job.written !== job.size) throw Error();
    job.committing = true;
    $("cancelTransfer").hidden = true;
    try {
      const file = await job.sink.commit();
      if (job !== incoming) return;
      if (file.size !== job.size) throw Error();
      disk.retain(job.sink);
      entry(false, job.name, {kind:"file",size:file.size,file,download:!job.sink.direct,
        state:job.sink.direct ? "Saved" : "Received in tab"});
    } catch { return stopReceiving(job, "Could not save this file. Check your available storage."); }
    incoming = null;
    progress();
    activity(job.sink.direct ? "Saved to your selected destination." : "Received in this tab. Download the file before leaving.");
    send({type:"received",id:job.id,saved:!!job.sink.direct});
    return;
  }
  if (msg.id !== tx?.id) return; // A crossed cancellation or late credit.
  switch (msg.type) {
    case "accept":
      if (!tx.waiting) throw Error();
      tx.waiting = false;
      stream(tx, channel);
      break;
    case "credit":
      if (!Number.isSafeInteger(msg.offset) || msg.offset < tx.written || msg.offset > tx.received) throw Error();
      tx.written = msg.offset;
      break;
    case "stop":
      send({type:"abort",id:tx.id});
      finishSend("Stopped");
      break;
    case "declined":
      if (!tx.waiting) throw Error();
      finishSend("Declined");
      break;
    case "received":
      if (!tx.sent) throw Error();
      finishSend(msg.saved ? "Saved" : "Received in tab");
      break;
    default: throw Error();
  }
}

async function stream(job, dc) {
  const file = job.files[0];
  activity("Sending " + job.name);
  try {
    while (job.received < file.size) {
      if (channel !== dc || job !== outgoing || dc.readyState !== "open") return;
      if (dc.bufferedAmount > windowBytes / 2 || job.received - job.written >= windowBytes) {
        await new Promise(resolve => setTimeout(resolve, 10));
        continue;
      }
      const bytes = await file.slice(job.received, job.received + frame).arrayBuffer();
      if (channel !== dc || job !== outgoing) return;
      if (!bytes.byteLength) throw Error();
      dc.send(bytes);
      job.received += bytes.byteLength;
      if (job.received % (frame * 8) === 0 || job.received === file.size) progress();
    }
    job.sent = true;
    progress();
    send({type:"end",id:job.id});
    activity("Waiting for confirmation…");
  } catch {
    if (channel === dc && job === outgoing && dc.readyState === "open") {
      send({type:"abort",id:job.id});
      finishSend("Read failed");
    }
  }
}

function offerNext(files) {
  if (!files.length) {
    outgoing = null;
    activity("File requests complete. Check each item above.");
  } else {
    const file = files[0];
    outgoing = {files, id:crypto.randomUUID(), waiting:true, received:0,written:0,size:file.size,name:file.name};
    send({type:"offer",id:outgoing.id,size:file.size,name:file.name});
    activity("Waiting for the other device to accept " + file.name);
  }
  progress();
  refreshComposer();
}
$("accept").onclick = () => acceptFile(false);
$("saveAs").onclick = () => acceptFile(true);
$("reject").onclick = rejectFile;
$("cancelTransfer").onclick = () => {
  if (incoming?.accepted && !incoming.committing) return stopReceiving(incoming, "Transfer cancelled.");
  if (!outgoing || outgoing.sent) return;
  send({type:"abort",id:outgoing.id});
  finishSend("Cancelled");
};
