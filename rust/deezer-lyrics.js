// Runs only in the Deezer player. Its session stays in this document. The
// host can collect one bounded result, never the session or the API response.
((id, version) => {
  if (window !== window.top || location.origin !== "https://www.deezer.com" ||
      typeof dzPlayer === "undefined") return;
  const song = dzPlayer.getCurrentSong() || {};
  if (String(dzPlayer.getSongId?.() || song.SNG_ID) !== id) return;

  const key = Symbol.for("deezer-discord-rpc.lyrics");
  window[key]?.cancel?.();
  const controller = new AbortController();
  let result = null;
  const request = window[key] = {
    read(track, sequence) {
      if (track !== id || sequence !== version || result === null) return null;
      request.cancel();
      return result;
    },
    cancel() {
      controller.abort();
      clearTimeout(expiry);
      if (window[key] === request) delete window[key];
    }
  };
  const expiry = setTimeout(request.cancel, 5000);
  const validTime = n => n != null && n !== "" && Number.isFinite(+n) && +n >= 0 && +n <= 86400000;
  const clean = s => typeof s === "string" ? s.trim().slice(0,512) : "";

  function extract(data) {
    const words = data?.synchronizedWordByWordLines;
    if (Array.isArray(words) && words.length <= 5000) {
      const lines = [];
      for (const row of words) {
        if (!Array.isArray(row?.words) || !validTime(row.start)) continue;
        const parts = row.words.filter(w => validTime(w?.start) && clean(w.word))
          .map(w => ({ms:+w.start, end:validTime(w.end) ? +w.end : null, lyric:clean(w.word)}));
        if (parts.length) lines.push({ms:+row.start, end:validTime(row.end) ? +row.end : null,
          lyric:parts.map(w => w.lyric).join(" "), words:parts});
      }
      if (lines.length) return {lines};
    }
    let rows = data?.synchronizedLines || data?.LYRICS_SYNC_JSON;
    if (typeof rows === "string") {
      try { rows = JSON.parse(rows); } catch { rows = []; }
    }
    if (Array.isArray(rows) && rows.length <= 5000) {
      const lines = rows.filter(row => validTime(row?.milliseconds))
        .map(row => ({ms:+row.milliseconds, lyric:clean(row.line),
          end:validTime(row.duration) && +row.duration > 0 ? +row.milliseconds + +row.duration : null}));
      if (lines.some(row => row.lyric)) return {lines};
    }
    const plain = data?.text || data?.LYRICS_TEXT;
    return typeof plain === "string" && plain.trim() ? {plain:plain.trim()} : {};
  }

  async function fetchLyrics() {
    const embedded = extract(typeof song.LYRICS === "object" && song.LYRICS ? song.LYRICS : song);
    if (embedded.lines) return embedded;
    const options = {method:"POST", redirect:"error", cache:"no-store", signal:controller.signal};
    try {
      const auth = await fetch("https://auth.deezer.com/login/renew?jo=p&rto=c&i=c",
        {...options, credentials:"include"});
      if (!auth.ok) throw Error();
      const {jwt} = await auth.json();
      if (typeof jwt !== "string" || !jwt) throw Error();
      const response = await fetch("https://pipe.deezer.com/api", {
        ...options, credentials:"omit",
        headers:{"Content-Type":"application/json", Authorization:"Bearer " + jwt},
        body:JSON.stringify({
          operationName:"GetLyrics", variables:{trackId:id},
          query:"query GetLyrics($trackId: String!) { track(trackId: $trackId) { lyrics {" +
            " text synchronizedLines { milliseconds duration line }" +
            " synchronizedWordByWordLines { start end words { start end word } } } } }"
        })
      });
      if (!response.ok || +response.headers.get("content-length") > 1024 * 1024) throw Error();
      const body = await response.json();
      const data = extract(body.data?.track?.lyrics);
      if (data.lines || data.plain) return data;
      if (body.errors?.length) throw Error();
      return embedded;
    } catch {
      return embedded.plain ? embedded : {error:true};
    }
  }
  fetchLyrics().then(data => {
    result = JSON.stringify(data).length <= 256 * 1024 ? data : {error:true};
  }).catch(() => { result = {error:true}; });
})("__TRACK__", __VERSION__)
