// Track identity and the playback clock are independent. Offsets and all cue
// times are milliseconds, including the word boundaries returned by Deezer.
const limit = 256 * 1024;
const karaoke = () => $("karaoke").getAttribute("aria-pressed") === "true";
let lines = [], cursor = -2, offset = 0, source = "", words = [];
let generation = 0, waiting, request, retryTimer, remoteKey, statusKey = "start";

function parseLrc(raw) {
  const offset = Number(raw.match(/\[offset:\s*([+-]?\d{1,6})\]/i)?.[1] || 0);
  const items = [];
  const stamp = /\[(\d{1,4}):([0-5]\d)(?:[.:](\d{1,3}))?\]/g;
  const wordStamp = /<(\d{1,4}):([0-5]\d)(?:[.:](\d{1,3}))?>/g;
  const millis = m => (+m[1]*60 + +m[2])*1000 + Number((m[3] || "").padEnd(3,"0")) - offset;
  for (const row of raw.split(/\r?\n/)) {
    const body = row.replace(stamp,"").trim().slice(0,2048);
    const lyric = body.replace(wordStamp,"").trim().slice(0,512);
    const stamps = [...row.matchAll(stamp)];
    const parts = [...body.matchAll(wordStamp)];
    const words = parts.map((m,i) => ({
      ms:millis(m), end:parts[i+1] ? millis(parts[i+1]) : null,
      lyric:body.slice(m.index+m[0].length,parts[i+1]?.index).trim()
    })).filter(w => w.lyric);
    for (const m of stamps) {
      const item = {ms:millis(m),lyric};
      if (stamps.length === 1 && parts[0]?.index === 0 && words.length) item.words = words;
      items.push(item);
      if (items.length >= 5000) return [];
    }
  }
  return items.some(line => line.lyric) ? items.sort((a,b) => a.ms - b.ms) : [];
}

function message(key, retry = false) {
  statusKey = key;
  text("message",t(key));
  show("again",retry);
}

function refreshLyricsLabels() {
  text("lyricTitle", song?.title || t("lyrics"));
  text("lyricArtist", song?.artist);
  text("message",t(statusKey));
  if (lines.length) {
    text("offset",source + "  ·  " + (offset>0?"+":"") + (offset/1000).toLocaleString(locale.code) + " s");
  } else if (source) text("plainSource",source + " · " + t("plain"));
}

function cancelLookup() {
  generation++;
  clearTimeout(waiting?.timer);
  clearTimeout(retryTimer);
  request?.abort();
  waiting = request = retryTimer = remoteKey = null;
}

function resetLines() {
  cancelLookup();
  source = "";
  lines = [];
  words = [];
  offset = 0;
  cursor = -2;
  for (const id of ["before","line","after","plain","plainSource"]) text(id,"");
  for (const id of ["sync","plain","plainSource","cues"]) show(id,false);
  message("");
}

function display(items, label, plain = "") {
  source = label;
  lines = items;
  cursor = -2;
  words = [];
  message("");
  show("cues",!!lines.length);
  show("sync",!!lines.length);
  show("plain",!lines.length);
  show("plainSource",!lines.length);
  text("plain",plain);
  $("plain").scrollTop = 0;
  refreshLyricsLabels();
  tick();
}

function loadLyrics(raw, label) {
  const items = parseLrc(raw);
  if (!items.length) return message("fileError",!!song?.song);
  display(items,label);
}

function adjust(ms) {
  offset = target(offset + ms,-30000,30000);
  refreshLyricsLabels();
  tick();
}

function wordCues(row, next) {
  if (row.words?.length) return row.words;
  // A line-only LRC has no syllable boundaries. Distribute its time by word
  // length, with a cap so the final word doesn't stretch over a long break.
  const parts = row.lyric.split(/\s+/);
  const length = parts.reduce((sum,part) => sum + part.length,0);
  const end = row.end > row.ms ? row.end : Math.min(next?.ms ?? Infinity,
    (song.duration || Infinity)*1000, row.ms + target(length*160,2000,9000));
  let used = 0;
  const boundary = () => row.ms + (end-row.ms)*used/length;
  return parts.map(lyric => {
    const ms = boundary();
    used += lyric.length;
    return {lyric,ms,end:boundary()};
  });
}

function renderLine(row, next) {
  words = [];
  $("line").classList.toggle("upcoming",!row?.lyric);
  text("line",row?.lyric || next?.lyric || "♪");
  if (!karaoke() || !row?.lyric) return;
  const parts = wordCues(row,next);
  const nodes = [];
  words = parts.map((part,i) => {
    const span = document.createElement("span");
    span.textContent = part.lyric;
    if (i) nodes.push(" ");
    nodes.push(span);
    const end = part.end > part.ms ? part.end : parts[i+1]?.ms ?? row.end ?? next?.ms ?? part.ms+500;
    return {span,ms:part.ms,end,fill:-1};
  });
  $("line").replaceChildren(...nodes);
}

function sync() {
  // A sample with no clock must not rewind the current line or trigger a fetch.
  if (song?.position == null && cursor !== -2) return;
  const timestamp = position() - offset;
  let left = 0, right = lines.length;
  while (left < right) {
    const mid = (left + right) >> 1;
    if (lines[mid].ms <= timestamp) left = mid + 1;
    else right = mid;
  }
  const i = left - 1;
  if (cursor !== i) {
    const advance = cursor >= 0 && i === cursor + 1;
    cursor = i;
    text("before",lines[i-1]?.lyric);
    renderLine(lines[i],lines[i+1]);
    text("after",lines[i]?.lyric ? lines[i+1]?.lyric : "");
    $("lines").scrollTop = 0;
    if (advance && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
      $("cues").animate([{opacity: .68, transform:"translateY(6px)"}, {opacity:1, transform:"none"}],
        {duration:220, easing:"ease-out"});
    }
  }
  if (!lines[i]?.lyric && lines[i+1] && song?.position != null) {
    const wait = "♪ " + time(Math.ceil((lines[i+1].ms-timestamp)/1000));
    if ($("before").textContent !== wait) text("before",wait);
  }
  for (const word of words) {
    const fill = target(Math.round(100*(timestamp-word.ms)/Math.max(1,word.end-word.ms)),0,100);
    if (word.fill === fill) continue;
    word.fill = fill;
    word.span.style.setProperty("--fill",fill + "%");
    word.span.classList.toggle("sung",fill === 100);
  }
}

function updateLyrics(changed) {
  artwork("lyricArt", song?.cover, "lyricAmbient");
  $("openFile").disabled = !song || (!song.song && song.position == null);
  refreshLyricsLabels();
  if (changed) return lookup();
  // Metadata may arrive after the ID. Retry a miss once the missing artist,
  // duration or album arrives, without disturbing a file or a successful sync.
  if (remoteKey != null && !request && !retryTimer && !lines.length && remoteKey !== signature())
    lookupRemote(false);
}

function lookup(retried = false) {
  resetLines();
  if (!song) return message("start");
  if (!song.song) return message(song.position == null ? "unavailable" : "openFile");
  message("deezerSearch");
  const id = song.id, version = generation;
  const deadline = performance.now() + 3200;
  const poll = () => {
    if (version !== generation || !waiting) return;
    if (performance.now() >= deadline) return receiveLyrics({id,version,result:{error:true}});
    post("lyrics",{id,version,start:false});
    waiting.timer = setTimeout(poll,200);
  };
  waiting = {retried,timer:setTimeout(poll,120)};
  post("lyrics",{id,version,start:true});
}

function receiveLyrics({id,version,result}) {
  if (!waiting || song?.id !== id || version !== generation) return;
  clearTimeout(waiting.timer);
  const {retried} = waiting;
  waiting = null;
  const valid = row => Number.isFinite(row?.ms) && row.ms >= 0 && typeof row.lyric === "string";
  if (Array.isArray(result?.lines) && result.lines.length <= 5000) {
    const items = result.lines.filter(valid).map(row => ({
      ms:row.ms, lyric:row.lyric.slice(0,512), end:Number.isFinite(row.end) ? row.end : null,
      words:Array.isArray(row.words) ? row.words.filter(valid).slice(0,512) : null
    }));
    if (items.some(row => row.lyric)) return display(items.sort((a,b) => a.ms-b.ms),"Deezer");
  }
  if (typeof result?.plain === "string" && result.plain.trim()) display([],"Deezer",result.plain);
  if ($("remote").checked) return lookupRemote(retried,result?.error);
  if (!source) {
    if (result?.error && !retried) retryTimer = setTimeout(() => lookup(true),1500);
    else message("choose",true);
  }
}

function signature() {
  return JSON.stringify([song.title,song.artist,song.album,song.duration]);
}

async function lrclib(endpoint, params, controller) {
  const max = endpoint === "search" ? 2*1024*1024 : limit;
  const timeout = setTimeout(() => controller.abort(),4000);
  try {
    const response = await fetch("https://lrclib.net/api/" + endpoint + "?" + new URLSearchParams(params), {
      credentials:"omit",referrerPolicy:"no-referrer",redirect:"error",cache:"no-store",signal:controller.signal
    });
    if (response.status === 404 || response.status === 400) return null;
    if (!response.ok || +response.headers.get("content-length") > max) throw Error();
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let size = 0, raw = "";
    for (;;) {
      const {done,value} = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > max) { controller.abort(); throw Error(); }
      raw += decoder.decode(value,{stream:true});
    }
    return JSON.parse(raw + decoder.decode());
  } finally {
    clearTimeout(timeout);
  }
}

// Broaden searches for collaborations and reissues without matching covers,
// live versions or a similarly named song just because it is the first hit.
const simpleTitle = value => value.replace(/\s*[\[(](?:feat\.?|ft\.?|with)\s+[^)\]]+[\])]/gi,"")
  .replace(/\s*(?:[-–(] *)?(?:\d{4} )?remaster(?:ed)?(?: \d{4})?\)?$/i,"").trim();
const firstArtist = value => value.split(/, |\s+(?:feat\.?|ft\.?)\s+/i)[0];
const normalize = value => value.normalize("NFD").toLowerCase().replace(/[\p{M}\p{P}\p{Z}]/gu,"");

function matches(records, track) {
  const title = normalize(simpleTitle(track.title)), artist = normalize(firstArtist(track.artist));
  const score = row => (track.album && typeof row.albumName === "string" && normalize(row.albumName) === normalize(track.album) ? 5 : 0)
    - (track.duration ? Math.abs(row.duration-track.duration) : 0);
  return records.slice(0,20).filter(row => typeof row?.trackName === "string" &&
    typeof row.artistName === "string" && title && artist &&
    normalize(simpleTitle(row.trackName)) === title && normalize(firstArtist(row.artistName)) === artist &&
    (!track.duration || Math.abs(row.duration-track.duration) <= 3))
    .sort((a,b) => score(b)-score(a));
}

async function lookupRemote(retried, deezerFailed = false) {
  if (!song?.song || !$("remote").checked) return;
  const track = song, version = generation;
  remoteKey = signature();
  if (!source) message("search");
  if (!track.artist) {
    if (!source && !retried) retryTimer = setTimeout(() => lookup(true),1200);
    else if (!source) message("notFound",true);
    return;
  }
  const controller = request = new AbortController();
  const exact = {track_name:track.title, artist_name:track.artist};
  if (track.album) exact.album_name = track.album;
  if (track.duration && track.duration <= 3600) exact.duration = String(track.duration);
  const search = {track_name:simpleTitle(track.title), artist_name:firstArtist(track.artist)};
  let failed = false;
  try {
    for (const [endpoint,params] of [["get",exact],["search",search]]) {
      const response = await lrclib(endpoint,params,controller);
      if (generation !== version) return;
      const records = endpoint === "search" ? matches(Array.isArray(response) ? response : [],track) : [response];
      for (const record of records) {
        if (!record || record.instrumental) continue;
        if (typeof record.syncedLyrics === "string" && record.syncedLyrics.length <= limit) {
          const items = parseLrc(record.syncedLyrics);
          if (items.length) return display(items,"LRCLIB");
        }
        if (!source && typeof record.plainLyrics === "string" && record.plainLyrics.trim() &&
            record.plainLyrics.length <= limit) display([],"LRCLIB",record.plainLyrics);
      }
    }
  } catch {
    failed = true;
  } finally {
    if (generation === version) request = null;
  }
  if (generation !== version || source) return;
  if (!retried && (failed || deezerFailed || remoteKey !== signature())) {
    retryTimer = setTimeout(() => lookup(true),1200);
  } else message(failed ? "networkError" : "notFound",true);
}

if (mode === "lyrics") {
  const grip = $("resizeLyrics");
  grip.onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0) return;
    event.preventDefault();
    grip.setPointerCapture(event.pointerId);
    const dx = innerWidth - event.screenX, dy = innerHeight - event.screenY;
    grip.onpointermove = grip.onpointerup = move => {
      if (move.pointerId !== event.pointerId) return;
      post("resize", {
        width: Math.max(0, Math.round(move.screenX + dx)),
        height: Math.max(0, Math.round(move.screenY + dy))
      });
    };
  };
  grip.onlostpointercapture = () => { grip.onpointermove = grip.onpointerup = null; };
  const saveOptions = () => post("lyrics_options",{lrclib:$("remote").checked,karaoke:karaoke()});
  $("earlier").onclick = () => adjust(-500);
  $("later").onclick = () => adjust(500);
  $("again").onclick = () => lookup();
  $("karaoke").onclick = () => {
    $("karaoke").setAttribute("aria-pressed",!karaoke());
    saveOptions();
    cursor = -2;
    tick();
  };
  $("remote").onchange = () => {
    saveOptions();
    if (source === "LRC" || (source === "Deezer" && lines.length) || waiting) return;
    if (source === "Deezer") {
      cancelLookup();
      if ($("remote").checked) lookupRemote(false);
    } else lookup();
  };
  $("openFile").onclick = () => $("file").click();
  $("file").onchange = async () => {
    const file = $("file").files[0];
    $("file").value = "";
    if (!file || !song) return;
    resetLines();
    const version = generation;
    if (!/\.lrc$/i.test(file.name) || file.size > limit)
      return message("fileError",!!song.song);
    try {
      const raw = await file.text();
      if (version === generation) loadLyrics(raw,"LRC");
    } catch { if (version === generation) message("fileError",!!song?.song); }
  };
}
