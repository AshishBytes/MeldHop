"use strict";

const icons = {
  menu:"M3 5h18M3 12h18M3 19h18",
  home:"M3 10 12 3l9 7v10q0 1-1 1h-5v-8H9v8H4q-1 0-1-1Z",
  folder:"M3 20h17q2 0 2-2V9q0-2-2-2h-8l-3-3H4Q2 4 2 6v12q0 2 1 2M2 10h20",
  devices:"M9 17H4q-2 0-2-2V6q0-2 2-2h13q2 0 2 2v1M7 17v4m-3 0h6M15 10h5q2 0 2 2v8q0 2-2 2h-5q-2 0-2-2v-8q0-2 2-2M17 19h1",
  desktop:"M4 3h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V5q0-2 2-2M12 17v4M8 21h8",
  phone:"M7 2h10q2 0 2 2v16q0 2-2 2H7q-2 0-2-2V4q0-2 2-2M11 19h2",
  settings:"M10 2h4l1 2 2 1 2-.2 2 3.5-1.3 1.8v3.8l1.3 1.8-2 3.5-2-.2-2 1-1 2h-4l-1-2-2-1-2 .2-2-3.5 1.3-1.8v-3.8L3 8.3l2-3.5 2 .2 2-1ZM16 12a4 4 0 1 0-8 0 4 4 0 1 0 8 0",
  search:"M18 10a8 8 0 1 0-16 0 8 8 0 1 0 16 0M16 16l6 6",
  filter:"M2 5h10m5 0h5M2 12h5m5 0h10M2 19h11m5 0h4M12 5a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M7 12a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M13 19a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0",
  clip:"M20 11 10 21C5 25-2 18 3 13L14 2c4-4 10 2 6 6L9 19c-2 2-5-1-3-3l10-10",
  clipboard:"M9 5H5v16h14V5h-4M9 3h6v4H9ZM9 11h6m-6 4h4",
  bookmark:"M5 3h14v18l-7-5-7 5Z",
  left:"M15 5l-7 7 7 7",right:"M9 5l7 7-7 7",close:"M5 5l14 14M5 19 19 5",
  history:"M3 4v6h6M3 10a9 9 0 1 1 1 7M12 7v6l4 2",
  mini:"M9 19H3V4h18v5M12 12h10v8H12Z",expand:"M3 9V3h6M3 15v6h6M15 3h6v6m0 6v6h-6",
  plus:"M4 12h16M12 4v16",download:"M12 2v13m-6-6 6 6 6-6M3 16v5h18v-5",
  file:"M5 2h9l5 5v15H5ZM14 2v6h5M9 13h6m-6 4h4"
};
function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg","svg");
  svg.setAttribute("class","icon");
  svg.setAttribute("viewBox","0 0 24 24");
  svg.setAttribute("aria-hidden","true");
  const path = document.createElementNS(svg.namespaceURI,"path");
  path.setAttribute("d",icons[name]);
  svg.append(path);
  return svg;
}
const all = query => Array.from(document.querySelectorAll(query));
for (const el of all("[data-icon]")) {
  el.title = el.getAttribute("aria-label") || el.textContent;
  el.prepend(icon(el.dataset.icon));
}
function make(tag,text,style) {
  const el = document.createElement(tag);
  if (text) el.textContent = text;
  if (style) el.className = style;
  return el;
}
function button(text, action, style) {
  const b = make("button",text,style);
  b.type = "button";
  b.onclick = action;
  return b;
}
function load(key, fallback) {
  try { return JSON.parse(localStorage.getItem("meldhop." + key)) ?? fallback; }
  catch { return fallback; }
}
function save(key,value) {
  try { localStorage.setItem("meldhop." + key, JSON.stringify(value)); return true; }
  catch { activity("Could not save changes. Check browser storage."); return false; }
}

let linked = false, page = "chat", section = "chat", peerName = "Other device";
let items = [], staged = [], draft = "", note = "", marking = false;
let saved = load("saved",[]);
let places = ["chat"], position = 0;
const titles = {chat:"Workspace",files:"Files",devices:"Devices",settings:"Settings",saved:"Saved messages"};
const online = () => channel?.readyState === "open";
const activeChat = () => page === "chat" && linked;
const local = () => page === "saved";
const phone = () => matchMedia("(max-width:700px)").matches;
function setPeerName(name) {
  peerName = name.trim() || "Other device";
  $("peerName").textContent = peerName;
  $("avatar").textContent = Array.from(peerName)[0].toUpperCase();
  $("recipient").textContent = peerName;
  $("connection").textContent = linked ? peerName : "Nearby device";
  if (activeChat()) $("title").textContent = peerName;
}
function connected() {
  linked = true;
  section = "chat";
  setPeerName("Other device");
  send({type:"name",value:$("alias").value.trim()});
  navigate("chat");
}
function clearSession() {
  linked = false;
  items = [];
  staged = [];
  draft = "";
  marking = false;
  places = ["chat"]; position = 0;
  $("fileList").replaceChildren();
  $("kind").value = $("fileSearch").value = $("direction").value = "";
  $("kind").hidden = true;
  document.body.classList.remove("mini");
  setPeerName("Other device");
  navigate("chat",false);
}
function navigate(to,record=true) {
  if (record && to !== page) {
    places.splice(++position);
    places.push(to);
  }
  if (local()) note = $("message").value;
  else draft = $("message").value;
  page = to;
  if (!activeChat()) document.body.classList.remove("mini");
  $("message").value = local() ? note : draft;
  $("message").placeholder = local() ? "Write a private note…" : phone() ? "Message or link…" : "Message, paste a link or drop files…";
  $("back").disabled = position === 0;
  $("next").disabled = position === places.length - 1;
  $("title").textContent = activeChat() ? peerName : titles[page];
  $("badge").textContent = local() ? "Local" : online() ? "Connected" : linked ? "Offline" : "Web";
  $("badge").classList.toggle("online", !local() && online());
  $("badge").hidden = page === "settings";
  $("leave").hidden = $("peer").hidden = $("mini").hidden = !linked;
  $("pair").hidden = page !== "chat" || linked;
  $("workspace").hidden = !activeChat() && !local();
  $("tools").hidden = !activeChat();
  $("filePage").hidden = page !== "files";
  $("devicePage").hidden = page !== "devices";
  $("settingsPage").hidden = page !== "settings";
  $("compose").hidden = !local() && !(activeChat() && online());
  $("clipIntro").hidden = !activeChat() || section !== "clipboard" || !online();
  $("savedIntro").hidden = !local();
  $("find").hidden = !local() && !$("find").value;
  $("kind").hidden = !activeChat() || !$("kind").value;
  for (const b of all("[data-page]")) {
    if (b.dataset.page === page && (b.id !== "peer" || linked)) b.setAttribute("aria-current","page");
    else b.removeAttribute("aria-current");
  }
  for (const b of all("[data-section]")) b.setAttribute("aria-pressed",String(b.dataset.section === section));
  $("connect").textContent = linked ? $("leave").textContent : "Connect a device";
  $("display").hidden = !online() || !navigator.mediaDevices?.getDisplayMedia;
  $("deviceHint").textContent = online() ? "Direct connection · Both tabs need to stay open. The other browser can see your device name." :
    linked ? "Disconnected. Save your files, then clear the session." : "Use an invitation to connect two browsers on the same Wi-Fi or hotspot.";
  $("content").scrollTop = 0;
  refreshComposer();
  renderItems();
  if (page === "files") renderFiles();
  if (page === "settings") updateUsage();
}
function changeSection(to) {
  section = to;
  $("kind").value = $("find").value = "";
  navigate("chat");
}
for (const b of all("[data-page]")) b.onclick = () => navigate(b.dataset.page);
for (const b of all("[data-section]")) b.onclick = () => changeSection(b.dataset.section);
$("new").onclick = () => navigate(linked ? "devices" : "chat");
$("connect").onclick = () => linked ? $("leave").click() : navigate("chat");
$("history").onclick = () => changeSection("history");
$("collapse").onclick = () => {
  const compact = matchMedia("(max-width:980px)").matches;
  document.body.classList.toggle(compact ? "expanded" : "small");
};
$("back").onclick = () => { if (position) navigate(places[--position],false); };
$("next").onclick = () => { if (position + 1 < places.length) navigate(places[++position],false); };
$("mini").onclick = $("miniRestore").onclick = () => {
  if (!linked) return;
  navigate("chat");
  document.body.classList.toggle("mini");
};
$("search").onclick = () => {
  $("find").hidden = !$("find").hidden;
  if ($("find").hidden) { $("find").value = ""; renderItems(); }
  else $("find").focus();
};
$("filter").onclick = () => {
  $("kind").hidden = !$("kind").hidden;
  if ($("kind").hidden) { $("kind").value = ""; renderItems(); }
};
$("find").oninput = $("kind").onchange = () => renderItems();
$("timeline").onscroll = () => {
  const t = $("timeline");
  $("jump").hidden = (!local() && section === "history") || t.scrollHeight - t.clientHeight - t.scrollTop < 130;
};
$("jump").onclick = () => { $("timeline").scrollTop = $("timeline").scrollHeight; };

function addSaved(text) {
  const next = [...saved,{text,time:Date.now(),mine:true,kind:"message"}];
  if (!save("saved",next)) return false;
  saved = next;
  return true;
}
function entry(mine,text,opts={}) {
  const item = {mine,text,time:Date.now(),...opts};
  if (item.download) {
    item.url = URL.createObjectURL(item.file);
    urls.add(item.url);
  }
  items.push(item);
  if (page === "files") renderFiles();
  if (!activeChat()) return;
  if (section === "history") return renderItems();
  const list = $("timeline");
  const follow = mine || list.scrollHeight - list.scrollTop - list.clientHeight < 100;
  if (visible(item)) {
    if (!list.childElementCount) showDay(item);
    list.append(bubble(item));
    $("empty").hidden = true;
    if (follow) $("jump").click();
  }
}
const time = item => new Date(item.time).toLocaleTimeString([], {hour:"numeric",minute:"2-digit"});
const link = text => /^https?:\/\/[^\s@/]+(?:\/[^\s]*)?$/i.test(text);
function fileDetails(item) {
  const detail = make("div",null,"detail");
  const name = make(item.url ? "a" : "b",item.text);
  if (item.url) { name.href = item.url; name.download = item.text; }
  detail.append(name,make("small",[sizeText(item.size),time(item),item.state].join(" · ")));
  return detail;
}
function bubble(item) {
  const el = make("article",null,item.mine ? "mine" : "");
  if (item.kind === "file") {
    el.classList.add("file");
    el.append(icon("file"),fileDetails(item));
    return el;
  }
  const msg = make(link(item.text) ? "a" : "span",item.text);
  if (link(item.text)) { msg.href = item.text; msg.target = "_blank"; msg.rel = "noopener noreferrer"; }
  el.append(msg,make("time",time(item)));
  const actions = make("div",null,"actions");
  const copy = button("Copy",async () => {
    try { await navigator.clipboard.writeText(item.text); copy.textContent = "Copied"; }
    catch { activity("Select the message and use your device’s Copy command."); }
  },"copyText");
  actions.append(copy);
  if (local()) actions.append(button("Remove",() => {
    const next = saved.filter(s => s !== item);
    if (save("saved",next)) { saved = next; renderItems(); }
  }));
  else if (item.kind !== "clipboard") actions.append(button("Save",e => {
    if (addSaved(item.text)) { e.target.textContent = "Saved"; e.target.disabled = true; }
  }));
  el.append(actions);
  return el;
}
function visible(item) {
  if (!item.text.toLowerCase().includes($("find").value.trim().toLowerCase())) return false;
  if (local()) return true;
  if (section === "clipboard" && item.kind !== "clipboard") return false;
  const kind = $("kind").value;
  return !kind || kind === (item.kind === "message" && link(item.text) ? "link" : item.kind);
}
function showDay(item) {
  const then = new Date(item.time);
  const date = then.toDateString() === new Date().toDateString() ? "Today" : then.toLocaleDateString();
  $("timeline").append(make("span",date,"date"));
}
function renderItems() {
  const timeline = $("timeline");
  timeline.replaceChildren();
  $("jump").hidden = true;
  if ($("workspace").hidden) return;
  const list = (local() ? saved : items).filter(visible);
  const log = !local() && section === "history";
  if (log) list.reverse();
  let day;
  for (const item of list) {
    const date = new Date(item.time).toDateString();
    if (date !== day) { showDay(item); day = date; }
    timeline.append(bubble(item));
  }
  $("empty").hidden = !!list.length;
  $("empty").textContent = $("find").value || $("kind").value ? "No matching messages or files." :
    local() ? "Write a note to keep on this device." : section === "clipboard" ?
    "Review a clipboard item before sharing it." : "Send a message, paste a link or drop files here.";
  if (!log) $("jump").click();
  else timeline.scrollTop = 0;
}
function renderFiles() {
  const view = $("fileList");
  view.replaceChildren();
  const query = $("fileSearch").value.trim().toLowerCase();
  for (const item of [...items].reverse()) {
    if (item.kind !== "file" || !item.text.toLowerCase().includes(query)) continue;
    const direction = item.mine ? "Sent" : "Received";
    if ($("direction").value && $("direction").value !== direction) continue;
    const row = make("div",null,"fileRow");
    row.append(icon("file"), fileDetails(item), make("small",direction));
    if (item.url) {
      const a = make("a","Download");
      a.href = item.url; a.download = item.text;
      row.append(a);
    }
    if (online() && item.mine) row.append(button("Send again",() => stage([item.file]),"soft"));
    view.append(row);
  }
  $("fileHint").textContent = linked ? "Download received files before clearing this tab. Folder selections send individual files." :
    "Choose files or a folder, then connect to a browser to send them.";
  if (!view.childElementCount) view.append(make("p",query ? "No files match this search." : "No shared files here yet."));
}
$("fileSearch").oninput = $("direction").onchange = renderFiles;
$("folder").onclick = () => $("directory").click();
$("pick").onclick = $("attach").onclick = () => $("files").click();

function stage(files) {
  for (const file of files) staged.push(file);
  navigate("chat");
  if (!linked) statusText(staged.length + " files selected. Connect a device to review and send.");
  else activity("Select the attachment list to review your files.");
  if ($("attachments").open) renderQueue();
}
for (const input of [$("files"),$("directory")]) input.onchange = () => {
  if (input.files.length) stage(Array.from(input.files));
  input.value = "";
};
$("clear").onclick = () => {
  staged = [];
  $("attachments").close();
  refreshComposer();
  if (!outgoing && !incoming) activity("");
};
function renderQueue() {
  const queue = $("fileQueue");
  queue.replaceChildren();
  $("reviewTitle").textContent = $("selectionName").textContent;
  let index = 0;
  function more() {
    const end = Math.min(index + 50, staged.length);
    while (index < end) {
      const file = staged[index++];
      const row = make("div",null,"fileRow");
      const detail = make("div",null,"detail");
      detail.append(make("b",file.webkitRelativePath || file.name),make("small",sizeText(file.size)));
      const remove = button("Remove",() => {
        staged.splice(staged.indexOf(file),1);
        if (!staged.length) return $("clear").click();
        row.remove();
        index--;
        refreshComposer();
        $("reviewTitle").textContent = $("selectionName").textContent;
      },"soft");
      remove.setAttribute("aria-label","Remove " + file.name);
      row.append(icon("file"),detail,remove);
      queue.append(row);
    }
    if (index < staged.length) queue.append(button("Show more", e => { e.currentTarget.remove(); more(); }));
  }
  more();
}
$("selection").onclick = () => { renderQueue(); $("attachments").showModal(); };
$("attachments").onclose = () => $("fileQueue").replaceChildren();
$("moreFiles").onclick = () => $("files").click();
function refreshComposer() {
  $("staged").hidden = !staged.length || local();
  $("selectionName").textContent = staged.length === 1 ? staged[0].name + " · " + sizeText(staged[0].size) :
    staged.length + " files · " + sizeText(staged.reduce((n,f) => n + f.size,0));
  $("recipient").hidden = $("attach").hidden = $("history").hidden = $("paste").hidden = local();
  $("send").textContent = local() ? "Save" : "Send";
  $("send").disabled = local() ? !$("message").value.trim() :
    !online() || !!outgoing || (!staged.length && !$("message").value.trim());
}
function resizeMessage() {
  $("message").style.height = "auto";
  $("message").style.height = $("message").scrollHeight + "px";
}
$("message").oninput = () => { resizeMessage(); refreshComposer(); };
$("message").onpaste = e => {
  if (!local() && e.clipboardData.files.length) {
    e.preventDefault();
    stage(Array.from(e.clipboardData.files));
  }
};
$("message").onkeydown = e => {
  if (e.key === "Enter" && !e.isComposing && !e.shiftKey && ($("enter").checked || e.ctrlKey || e.metaKey)) {
    e.preventDefault(); $("send").click();
  }
};
$("review").onclick = $("paste").onclick = async () => {
  if (!online()) return;
  const dc = channel;
  try {
    const text = await navigator.clipboard.readText();
    if (dc !== channel || !text.trim()) return;
    if (text.length > 3000) return activity("Clipboard text exceeds 3,000 characters.");
    if ($("message").value && !confirm("Replace this draft with the clipboard text?")) return;
    changeSection("clipboard");
    $("message").value = text;
    marking = true;
    refreshComposer(); resizeMessage();
    $("message").focus();
    activity("Review your clipboard text before sending.");
  } catch { activity("Clipboard unavailable. Paste into the message field to review it."); }
};
$("compose").onsubmit = e => {
  e.preventDefault();
  const value = $("message").value.trim();
  if (local()) {
    if (!value || !addSaved(value)) return;
    note = ""; renderItems();
  } else {
    if (!online() || outgoing || staged.some(f => f.name.length > 255)) return activity("Use shorter file names.");
    if (value) {
      const clipboard = marking || section === "clipboard";
      send({type:"message",value,clipboard});
      entry(true,value,{kind:clipboard ? "clipboard" : "message"});
      marking = false;
      activity("");
    }
    if (staged.length) {
      const files = staged;
      staged = [];
      changeSection("chat");
      offerNext(files);
    }
    draft = "";
  }
  $("message").value = "";
  resizeMessage();
  refreshComposer();
};
window.addEventListener("dragover",e => {
  if (e.dataTransfer.types.includes("Files")) {
    e.preventDefault();
    document.querySelector("main").classList.add("dragging");
  }
});
window.addEventListener("dragleave",e => { if (!e.relatedTarget) document.querySelector("main").classList.remove("dragging"); });
window.addEventListener("drop",e => {
  e.preventDefault();
  document.querySelector("main").classList.remove("dragging");
  if (e.dataTransfer.files.length) stage(Array.from(e.dataTransfer.files));
});

const prefs = load("preferences",{});
const accents = ["blue","violet","teal","rose","amber","slate"];
function applyPrefs() {
  const root = document.documentElement;
  root.dataset.theme = prefs.mode || "system";
  root.dataset.accent = prefs.accent || "blue";
  for (const name of ["motion","large"]) root.classList.toggle(name,!!prefs[name]);
  for (const b of $("accents").children) b.setAttribute("aria-pressed",String(b.dataset.accent === root.dataset.accent));
}
for (const name of accents) {
  const b = button("",() => { prefs.accent = name; applyPrefs(); save("preferences",prefs); });
  b.dataset.accent = name;
  b.title = name;
  b.setAttribute("aria-label",name);
  $("accents").append(b);
}
for (const id of ["mode","enter","motion","large"]) {
  const field = $(id);
  const property = id === "mode" ? "value" : "checked";
  field[property] = prefs[id] ?? (id === "mode" ? "system" : id === "enter" && !phone());
  field.onchange = () => { prefs[id] = field[property]; applyPrefs(); save("preferences",prefs); };
}
applyPrefs();
$("alias").value = load("name",phone() ? "My phone" : "My browser");
$("rename").onsubmit = e => {
  e.preventDefault();
  const value = $("alias").value.trim();
  if (!value) return;
  if (save("name",value)) {
    if (online()) send({type:"name",value});
    activity("Device name saved.");
  }
};
async function updateUsage() {
  try {
    const {quota,usage} = await navigator.storage.estimate();
    $("usage").textContent = sizeText(Math.max(0,quota-usage)) + " available to this site (estimate).";
  } catch { $("usage").textContent = "Storage estimate unavailable."; }
}
$("clearSaved").onclick = () => {
  if (confirm("Remove all saved messages from this browser?") && save("saved",[])) {
    saved = []; activity("Saved messages cleared.");
  }
};
const match = (text,q) => q.toLowerCase().trim().split(/\s+/).every(word => text.toLowerCase().includes(word));
$("preferences").oninput = () => {
  const panels = all("[data-keywords]");
  for (const panel of panels) panel.hidden = !match(panel.dataset.keywords + " " + panel.textContent,$("preferences").value);
  $("noSettings").hidden = panels.some(el => !el.hidden);
  if ($("preferences").value.trim() && !$("updates").parentElement.hidden) $("updates").open = true;
};
function showSettings(query) {
  navigate("settings");
  $("preferences").value = query;
  $("preferences").oninput();
  if (query === "updates") $("updates").open = true;
}
const commands = [
  ...Object.entries(titles).map(([to,name]) => [name, () => to === "settings" ? showSettings("") : navigate(to)]),
  ["Appearance and accent colors",() => showSettings("theme")],
  ["Layout and accessibility",() => showSettings("layout")],
  ["Storage and privacy",() => showSettings("storage")],
  ["About and updates",() => showSettings("updates")],
  ["Attach files",() => $("files").click()]
];
$("lookup").oninput = () => {
  $("matches").replaceChildren();
  const options = linked ? [...commands,["Clipboard",() => changeSection("clipboard")],
    ["History",() => changeSection("history")],["Mini window",() => $("mini").click()]] : commands;
  for (const [label,go] of options) if (match(label,$("lookup").value)) {
    $("matches").append(button(label,() => { $("commands").close(); go(); }));
  }
  if (!$("matches").childElementCount) $("matches").textContent = "No matching pages or settings.";
};
$("lookup").onkeydown = e => {
  if (e.key === "Enter") { e.preventDefault(); $("matches").querySelector("button")?.click(); }
  if (e.key === "ArrowDown") { e.preventDefault(); $("matches").querySelector("button")?.focus(); }
};
$("finder").onclick = () => {
  $("lookup").value = "";
  $("lookup").oninput();
  $("commands").showModal();
  $("lookup").focus();
};
document.addEventListener("keydown",e => {
  if (document.querySelector("dialog[open]")) return;
  if (e.key === "Escape") document.body.classList.remove("mini");
  if (!e.ctrlKey && !e.metaKey) return;
  const key = e.key.toLowerCase();
  if (key === "k") { e.preventDefault(); $("finder").click(); }
  if (key === ",") { e.preventDefault(); showSettings(""); }
  if (key === "m" && linked) { e.preventDefault(); $("mini").click(); }
});
window.addEventListener("storage",e => {
  if (e.key === "meldhop.saved") { saved = load("saved",[]); if (local()) renderItems(); }
});
navigate("chat",false);
