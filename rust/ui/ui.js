"use strict";
const $ = id => document.getElementById(id);
const mode = document.documentElement.dataset.mode;
const post = (action, value) => window.ipc.postMessage(JSON.stringify({action, value}));
const text = (id, value) => { $(id).textContent = value || ""; };
const show = (id, visible) => { $(id).hidden = !visible; };
const time = s => Math.floor(s / 60) + ":" + String(Math.floor(s % 60)).padStart(2, "0");
const target = (n, low, high) => Math.min(high, Math.max(low, n));
function artwork(id, src) {
  const img = $(id).querySelector("img");
  const svg = $(id).querySelector("svg");
  if (img.getAttribute("src") === (src || null)) return;
  img.hidden = true;
  svg.style.display = "";
  img.onerror = () => { img.hidden = true; svg.style.display = ""; };
  img.onload = () => { img.hidden = false; svg.style.display = "none"; };
  if (src) img.src = src;
  else img.removeAttribute("src");
}
for (const el of document.querySelectorAll("[data-cmd]")) {
  el.onclick = () => post("control", el.dataset.cmd);
}

const rootKeys = ["language","auto_update","share","display","block_trackers","restore","quit_on_close","tooltip"];
const presenceKeys = ["name","details","state","album","cover","clock","links","first",
  "first_label","second","second_label","uploads","podcasts","radio","exclusions","delay"];
let saved, timer, currentTab, latestJournal;
let locale = /*__LANG__*/null;
const t = key => locale.strings[key] ?? "";
function translate(data) {
  locale = data;
  document.documentElement.lang = data.code;
  document.documentElement.dir = data.code === "ar" ? "rtl" : "ltr";
  for (const el of document.querySelectorAll("[data-i]")) el.textContent = t(el.dataset.i);
  for (const el of document.querySelectorAll("[data-aria]")) {
    el.title = el.ariaLabel = t(el.dataset.aria);
  }
  $("language").replaceChildren(new Option(t("system"),""),
    ...data.choices.map(([code,name]) => new Option(name,code)));
  for (const id of ["first","second"]) {
    $(id).replaceChildren(...["none","track","artist","album"].map(key=>new Option(t(key),key)));
  }
  for (const opt of document.querySelectorAll("option[value=artist_title],option[value=title_artist]"))
    opt.textContent = opt.value.split("_").map(t).join(" – ");
  const half = (0.5).toLocaleString(data.code);
  text("earlier","− " + half + " s");
  text("later","+ " + half + " s");
  if (latestJournal) journal(latestJournal);
}
function tab(name) {
  if (!name || name === currentTab) return;
  currentTab = name;
  post("tab",name);
  for (const el of document.querySelectorAll("[data-tab]")) {
    const active = name === el.dataset.tab;
    show(el.dataset.tab, active);
    el.setAttribute("aria-pressed", active);
  }
  $("scroll").scrollTop = 0;
  if (name === "privacy" && latestJournal) journal(latestJournal);
}
function values(keys) {
  return Object.fromEntries(keys.map(id => {
    const el = $(id);
    return [id, el.type === "checkbox" ? el.checked : el.type === "number" ? el.valueAsNumber : el.value];
  }));
}
function edit() {
  return {...values(rootKeys), presence:values(presenceKeys)};
}
function dependents() {
  show("custom", $("display").value === "custom");
  $("album").disabled = !$("cover").checked;
  for (const id of ["first","second"]) $(id + "_label").disabled = $(id).value === "none";
  show("resume", saved?.last.id && $("restore").checked);
}
function populate(config) {
  clearTimeout(timer);
  saved = config;
  for (const id of [...rootKeys,...presenceKeys]) {
    const el = $(id);
    const v = config[id] ?? config.presence[id];
    if (el.type === "checkbox") el.checked = v;
    else el.value = v;
  }
  dependents();
  $("save").disabled = $("cancel").disabled = true;
  $("install").disabled = false;
  text("result","");
}
function change() {
  clearTimeout(timer);
  dependents();
  $("cancel").disabled = false;
  $("install").disabled = true;
  const draft = edit();
  const bytes = s => new TextEncoder().encode(s).length;
  const invalid = !Number.isInteger(draft.presence.delay) || !$("delay").validity.valid ||
    Object.entries(draft.presence).some(([k,v]) => typeof v === "string" &&
        /[\u0000-\u001f\u007f-\u009f]/.test(k === "exclusions" ? v.replace(/[\n\r]/g,"") : v)) ||
    bytes(draft.presence.exclusions) > 1024 ||
    ["name","details","state","album"].some(id => bytes(draft.presence[id]) > 384);
  const error = invalid ? t("invalid") : "";
  $("save").disabled = !!error;
  text("result",error || t("dirty"));
  if (!error) timer = setTimeout(() => post("preview", draft), 100);
}
function preview(data) {
  const p = data.payload;
  text("demo", t(data.demo ? "demo" : data.playing ? "playing" : "stopped"));
  text("activity", p.name);
  text("line1", p.details);
  text("line2", p.state);
  text("line3", p.assets?.large_text || data.caption);
  $("art").title = p.assets?.large_text || data.caption || "";
  show("art", data.cover && (data.demo || p.assets));
  artwork("art", p.assets?.large_image);
  show("clockView", p.timestamps);
  if (p.timestamps) {
    const total = p.timestamps.end - p.timestamps.start;
    const pos = target(Math.floor(Date.now()/1000) - p.timestamps.start,0,total);
    $("elapsed").value = pos / total;
    text("start", time(pos)); text("end", time(total));
  }
  $("buttons").replaceChildren(...(p.buttons || []).map(b => {
    const el = document.createElement("div");
    el.textContent = b.label;
    el.title = b.url;
    return el;
  }));
  const delay = $("delay").valueAsNumber;
  text("hint", !data.allowed ? t("excluded") : !$("share").checked ? t("local") :
    !data.playing ? t("stopped") : delay ? "⏱ " + delay + " s" : "");
}
function journal(data) {
  latestJournal = data;
  if (currentTab !== "privacy") return;
  text("total", data.total.toLocaleString(locale.code));
  show("empty", !data.rows.length);
  $("clear").disabled = !data.rows.length;
  const format = new Intl.DateTimeFormat(locale.code, {timeStyle:"medium"});
  $("rows").replaceChildren(...data.rows.map(r => {
    const row = document.createElement("div");
    row.className = "logRow";
    for (const field of [format.format(r.at * 1000),r.host || t("masked"),t(r.reason)]) {
      const el = document.createElement("span");
      el.textContent = field;
      row.append(el);
    }
    return row;
  }));
}
if (mode === "settings") {
  for (const el of document.querySelectorAll("[data-tab]")) el.onclick = () => tab(el.dataset.tab);
  let field = $("details");
  for (const id of ["name","details","state","album"]) $(id).onfocus = () => { field = $(id); };
  for (const button of $("tokens").children) button.onclick = () => {
    if (field.disabled || !field.offsetWidth) field = $("details");
    const s = button.textContent;
    if (field.value.length - field.selectionEnd + field.selectionStart + s.length <= field.maxLength) {
      field.setRangeText(s,field.selectionStart,field.selectionEnd,"end");
      field.focus();
      change();
    }
  };
  for (const id of [...rootKeys,...presenceKeys]) $(id).oninput = change;
  $("clear").onclick = () => post("clear");
  $("startup").onchange = () => {
    $("startup").disabled = true;
    post("startup",$("startup").checked);
  };
  $("resume").onclick = () => post("resume");
  $("cancel").onclick = () => { populate(saved); post("preview",edit()); };
  $("save").onclick = () => { clearTimeout(timer); post("save",edit()); };
}

let song, identity, sampled;
function position() {
  if (song?.position == null) return 0;
  const extrapolate = song.playing ? Math.min(performance.now()-sampled,3500) : 0;
  return Math.min(song.position + extrapolate, song.duration * 1000);
}
function now(data) {
  const key = data && JSON.stringify([data.id,data.title,data.artist,data.album,data.duration,data.position != null]);
  const changed = key !== identity;
  song = data;
  identity = key;
  sampled = performance.now();
  if (mode === "mini") {
    text("miniTitle",song?.title || t("idle"));
    text("miniArtist",song ? song.artist : t("start"));
    artwork("miniArt",song?.cover);
    $("playIcon").setAttribute("href",song?.playing ? "#pause" : "#play");
  } else if (mode === "lyrics") {
    text("lyricTitle", song ? [song.title,song.artist].filter(Boolean).join(" · ") : t("lyrics"));
    $("openFile").disabled = song?.position == null;
    if (changed) {
      resetLines();
      lookup();
    }
  }
  tick();
}
function tick() {
  if (mode === "mini") {
    const elapsed = position()/1000;
    $("position").value = song?.duration ? elapsed/song.duration : 0;
    text("time",song?.duration ? time(elapsed) : "");
  } else if (lines.length) sync();
  clearTimeout(timer);
  if (song?.playing && song.position != null && (mode === "mini" || lines.length) && !document.hidden)
    timer = setTimeout(tick,mode === "mini" ? 500 : 160);
}

// Keep at most one lyric source in memory. All offsets are milliseconds.
let lines = [], cursor = -2, offset = 0, request, generation = 0, source = "";
function parseLrc(raw) {
  const offset = Number(raw.match(/\[offset:\s*([+-]?\d{1,6})\]/i)?.[1] || 0);
  const items = [];
  const stamp = /\[(\d{1,4}):([0-5]\d)(?:[.:](\d{1,3}))?\]/g;
  for (const row of raw.split(/\r?\n/)) {
    const lyric = row.replace(stamp,"").trim().slice(0,512);
    for (const m of row.matchAll(stamp)) {
      const ms = (+m[1]*60 + +m[2])*1000 + Number((m[3] || "").padEnd(3,"0")) - offset;
      items.push({ms,lyric});
      if (items.length >= 5000) return [];
    }
  }
  return items.some(line => line.lyric) ? items.sort((a,b) => a.ms - b.ms) : [];
}
function resetLines() {
  generation++;
  request?.abort();
  request = null;
  source = "";
  lines = [];
  offset = 0;
  cursor = -2;
  for (const id of ["before","line","after","message"]) text(id,"");
  show("sync",false);
}
function sync() {
  const timestamp = position() - offset;
  let left = 0, right = lines.length;
  while (left < right) {
    const mid = (left + right) >> 1;
    if (lines[mid].ms <= timestamp) left = mid + 1;
    else right = mid;
  }
  const i = left - 1;
  if (cursor === i) return;
  cursor = i;
  text("before",lines[i-1]?.lyric);
  text("line",lines[i]?.lyric || "…");
  text("after",lines[i+1]?.lyric);
}
function adjust(ms) {
  offset = target(offset + ms,-30000,30000);
  text("offset",source + "  ·  " + (offset>0?"+":"") + (offset/1000).toLocaleString(locale.code) + " s");
  tick();
}
function loadLyrics(raw, label) {
  lines = parseLrc(raw);
  if (!lines.length) { text("message",t("notFound")); return; }
  source = label;
  text("message","");
  show("sync",true);
  adjust(0);
}
const limit = 256 * 1024;
async function lookup() {
  if (!song) return text("message",t("start"));
  if (song.position == null) return text("message",t("unavailable"));
  if (!$("remote").checked) return text("message",t("choose"));
  if (!song.song || !song.artist || !song.duration || !song.album)
    return text("message",t("choose"));
  const version = generation;
  const controller = new AbortController();
  request = controller;
  const timeout = setTimeout(() => controller.abort(),10000);
  text("message",t("search"));
  try {
    const params = new URLSearchParams({track_name:song.title, artist_name:song.artist,
      album_name:song.album, duration:String(song.duration)});
    const response = await fetch("https://lrclib.net/api/get?" + params, {
      credentials:"omit",referrerPolicy:"no-referrer",redirect:"error",cache:"no-store",signal:controller.signal
    });
    if (version !== generation) return;
    if (response.status === 404) return text("message",t("notFound"));
    if (!response.ok || +response.headers.get("content-length") > limit) throw Error();
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let size = 0, raw = "";
    for (;;) {
      const {done,value} = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > limit) { controller.abort(); throw Error(); }
      raw += decoder.decode(value,{stream:true});
    }
    const result = JSON.parse(raw + decoder.decode());
    if (version !== generation) return;
    if (typeof result.syncedLyrics === "string" && result.syncedLyrics)
      loadLyrics(result.syncedLyrics,"LRCLIB");
    else text("message",t("notFound"));
  } catch {
    if (version === generation) text("message","LRCLIB · " + t("unavailable"));
  } finally {
    clearTimeout(timeout);
    if (version === generation) request = null;
  }
}
if (mode === "lyrics") {
  $("earlier").onclick = () => adjust(-500);
  $("later").onclick = () => adjust(500);
  $("remote").onchange = () => {
    if (source !== "LRC") { resetLines(); lookup(); }
  };
  $("openFile").onclick = () => $("file").click();
  $("file").onchange = async () => {
    const file = $("file").files[0];
    $("file").value = "";
    if (!file || !song) return;
    resetLines();
    const version = generation;
    if (!/\.lrc$/i.test(file.name) || file.size > limit)
      return text("message",t("fileError"));
    try {
      const raw = await file.text();
      if (version === generation) loadLyrics(raw,"LRC");
    } catch { if (version === generation) text("message",t("fileError")); }
  };
}
if (mode !== "settings") document.addEventListener("visibilitychange",tick);

window.receive = (topic,data) => {
  switch (topic) {
    case "locale":
      translate(data);
      if (mode === "mini") now(song);
      if (mode === "lyrics") {
        text("lyricTitle", song ? [song.title,song.artist].filter(Boolean).join(" · ") : t("lyrics"));
        if (lines.length) {text("message",""); adjust(0);}
        else if (song) text("message", t("choose"));
      }
      break;
    case "updates": {
      const preparing = data.status === "downloading";
      const ready = data.status === "ready";
      show("check", !preparing && !ready);
      $("check").disabled = data.status === "checking";
      show("install",ready);
      show("updateProgress",preparing);
      $("updateProgress").value = data.progress || 0;
      $("updateState").classList.toggle("error", ["checkFailed","updateFailed"].includes(data.status));
      const percent = preparing && (data.progress || 0) + " %";
      text("updateState", [t(data.status), data.version && "v" + data.version, percent].filter(Boolean).join(" · "));
      break;
    }
    case "settings":
      populate(data.config);
      tab(data.tab);
      text("version","v" + data.version);
      $("tooltip").options[1].textContent = "v" + data.version;
      $("tooltip").options[2].textContent = "Deezer v" + data.version;
      show("updateBox",data.windows);
      show("win",data.windows);
      $("startup").disabled = data.startup == null;
      $("startup").checked = !!data.startup;
      $("block_trackers").disabled = !data.windows;
      if (!data.windows) text("privacyInfo",t("unavailable"));
      break;
    case "startup":
      $("startup").disabled = false;
      $("startup").checked = data.ok ? data.enabled : !data.enabled;
      text("result",data.ok ? t("saved") : t("failed"));
      break;
    case "status":
      text("status",data.text);
      show("suspend",data.share);
      show("retry",data.retry);
      text("suspend",data.paused ? t("resume") : t("pause"));
      break;
    case "result": text("result",data); break;
    case "preview": preview(data); break;
    case "journal": journal(data); break;
    case "tab": tab(data); break;
    case "now": now(data); break;
  }
};
translate(locale);
post("ready");
