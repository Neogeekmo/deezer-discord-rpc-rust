"use strict";
const $ = id => document.getElementById(id);
const mode = document.documentElement.dataset.mode;
const post = (action, value) => window.ipc.postMessage(JSON.stringify({action, value}));
const text = (id, value) => { $(id).textContent = value || ""; };
const show = (id, visible) => { $(id).hidden = !visible; };
const time = s => Math.floor(s / 60) + ":" + String(Math.floor(s % 60)).padStart(2, "0");
const target = (n, low, high) => Math.min(high, Math.max(low, n));
function artwork(id, src, backdrop) {
  const img = $(id).querySelector("img");
  const svg = $(id).querySelector("svg");
  if (img.getAttribute("src") === (src || null)) return;
  img.hidden = true;
  svg.style.display = "";
  img.onerror = () => { img.hidden = true; svg.style.display = ""; };
  img.onload = () => { img.hidden = false; svg.style.display = "none"; };
  if (src) img.src = src;
  else img.removeAttribute("src");
  if (backdrop) {
    const ambient = $(backdrop);
    ambient.hidden = true;
    ambient.onload = () => { ambient.hidden = false; };
    if (src) ambient.src = src;
    else ambient.removeAttribute("src");
  }
}
for (const el of document.querySelectorAll("[data-cmd]")) {
  el.onclick = () => post("control", el.dataset.cmd);
}

const rootKeys = ["language","theme","auto_update","share","display","block_trackers","restore","quit_on_close","tooltip"];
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
  document.documentElement.dataset.theme = $("theme").value;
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
/*__MINI__*/
function position() {
  if (song?.position == null) return 0;
  const extrapolate = song.playing ? Math.min(performance.now()-sampled,3500) : 0;
  return Math.min(song.position + extrapolate, song.duration * 1000);
}
function now(data) {
  // The playback clock and album can be missing or change during buffering.
  const key = data?.song ? data.id : data && JSON.stringify([data.id,data.title,data.artist]);
  const changed = key !== identity;
  song = data;
  identity = key;
  sampled = performance.now();
  if (mode === "mini") {
    updateMini(changed);
  } else if (mode === "lyrics") {
    updateLyrics(changed);
  }
  tick();
}
function tick() {
  if (mode === "mini") {
    tickMini();
  } else if (lines.length) sync();
  clearTimeout(timer);
  if (song?.playing && song.position != null && (mode === "mini" || lines.length) && !document.hidden)
    timer = setTimeout(tick,mode === "mini" ? 500 : karaoke() ? 50 : 160);
}

/*__LYRICS__*/
if (mode !== "settings") {
  document.addEventListener("visibilitychange",tick);
  for (const button of $(mode).querySelectorAll("[data-window]"))
    button.onclick = () => post(button.dataset.window);
  $(mode).onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0 || event.target.closest("button, input:enabled, label")) return;
    if (mode === "mini" || event.target.closest(".lyricHeader")) post("drag");
  };
  document.addEventListener("keydown", event => {
    if (event.key === "Escape") post("close");
  });
}

window.receive = (topic,data) => {
  switch (topic) {
    case "locale":
      translate(data);
      if (mode === "mini") updateMini(false);
      if (mode === "lyrics") refreshLyricsLabels();
      break;
    case "lyricsOptions":
      $("remote").checked = data.lrclib;
      $("karaoke").setAttribute("aria-pressed",data.karaoke);
      break;
    case "lyrics": receiveLyrics(data); break;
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
if (mode === "mini") updateMini(false);
post("ready");
