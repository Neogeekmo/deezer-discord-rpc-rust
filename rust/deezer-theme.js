// Only style the bottom playback bar, without editing Deezer's React nodes.
(css => {
  if (window !== top || location.origin !== "https://www.deezer.com") return;
  const key = Symbol.for("deezer-discord-rpc.theme");
  if (window[key]) {
    const {sheet, onLoad} = window[key];
    document.removeEventListener("load", onLoad, true);
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter(item => item !== sheet);
    delete window[key];
  }
  if (!css) return;

  const sheet = new CSSStyleSheet();
  sheet.replaceSync(css);
  const player = sheet.cssRules[sheet.insertRule("#page_player {}")].style;
  const cover = '#page_player [data-testid="item_cover"] img';
  function tint() {
    const src = document.querySelector(cover)?.currentSrc || "";
    // Reuse a displayed Deezer image, never an arbitrary URL or a listening poll.
    if (/^https:\/\/[a-z0-9-]+\.dzcdn\.net\/images\/[a-z0-9_./-]+$/i.test(src))
      player.setProperty("--rpc-cover", 'url("' + src + '")');
    else player.removeProperty("--rpc-cover");
  }
  function onLoad(event) {
    if (event.target.matches?.(cover)) tint();
  }
  document.adoptedStyleSheets.push(sheet);
  document.addEventListener("load", onLoad, true);
  window[key] = {sheet, onLoad};
  tint();
})(__STYLE__)
