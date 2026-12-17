// Evaluated by the host in the top-level document. No installed listener or privileged API.
(() => {
  try {
    if (window !== window.top || location.origin !== "https://www.deezer.com" ||
        typeof dzPlayer === "undefined") return null;

    const p = dzPlayer;
    const type = p.getPlayerType();
    if (type === "ad") return null;
    const song = p.getCurrentSong() || {};
    const live = type === "radio" && p.getRadioType?.() === "livestream";
    const media = p.getMediaType?.();
    const kind = live ? "live" : media === "episode" ? "episode" :
      media === "song" ? "song" : type === "mod" ? "upload" : null;
    if (!kind) return null;

    const text = value => typeof value === "string" ? value.slice(0, 256) : "";
    const id = value => String(value ?? "").slice(0, 32);
    const seconds = value => value != null && value !== "" && Number.isFinite(+value) && +value >= 0
      ? Math.floor(+value) : null;
    const caption = text(document.querySelector('[data-testid="miniplayer_container"] .marquee-content')?.textContent);
    const title = p.getSongTitle?.() || song.SNG_TITLE || song.EPISODE_TITLE || song.LIVESTREAM_TITLE || caption;
    const version = text(song.VERSION).trim();
    const position = live ? null : p.getPosition?.();
    const artists = Array.isArray(song.ARTISTS)
      ? song.ARTISTS.slice(0, 12).map(a => text(a?.ART_NAME)).filter(Boolean).join(", ")
      : "";
    return {
      kind,
      playing: p.isPlaying() === true,
      position_ms: live || position == null || position === "" ? null : seconds(position * 1000),
      title: text(title) + (version && !text(title).endsWith(version) ? " " + version : ""),
      artist: text(artists || p.getArtistName?.() || song.ART_NAME || song.SHOW_NAME || caption.split(" · ")[1]),
      album: text((live ? song.LIVESTREAM_TITLE : p.getAlbumTitle?.() || song.ALB_TITLE) || song.SHOW_NAME),
      track_id: id(p.getSongId?.() || song.SNG_ID || song.EPISODE_ID),
      artist_id: id(song.ART_ID),
      album_id: id(song.ALB_ID),
      cover: text(song.LIVESTREAM_IMAGE_MD5 || song.EPISODE_IMAGE_MD5 || song.SHOW_ART_MD5 || p.getCover?.()),
      duration: live ? null : seconds(p.getDuration?.()) || seconds(song.DURATION),
      remaining: live ? null : seconds(p.getRemainingTime?.())
    };
  } catch {
    return null;
  }
})()
