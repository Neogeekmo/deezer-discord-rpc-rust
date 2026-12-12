((label, update) => {
  if (location.origin !== "https://www.deezer.com" || window !== top || !document.body) return;
  const id = "deezer-discord-rpc-settings";
  document.getElementById(id)?.remove();
  const host = document.createElement("div");
  host.id = id;
  // Sit just before notifications and the avatar, outside Deezer's React tree.
  host.style.cssText = "position:fixed;inset-inline-end:100px;top:18px;z-index:1000;width:38px;height:38px;color:white";
  const root = host.attachShadow({mode:"closed"});
  const style = document.createElement("style");
  style.textContent = `
    a {position:relative;color:inherit;background:#19171d;border-radius:50%;
       transition:background-color 120ms,color 120ms}
    a:focus-visible {outline:2px solid #bc77ff;outline-offset:2px}
    @media (hover:hover) {a:hover {background:#33253f;color:#bc77ff}}
    @media (prefers-reduced-motion:no-preference) {
      a {transition-property:background-color,color,transform}
      a:active {transform:scale(.96)}
    }
  `;
  const button = document.createElement("a");
  button.href = "https://settings.invalid/deezer-discord-rpc";
  button.target = "_blank";
  button.rel = "noopener noreferrer";
  button.title = button.ariaLabel = [label, update].filter(Boolean).join(" · ");
  // Keep the keyboard and pointer target intact even if a page CSP blocks the style tag.
  button.style.cssText = "min-width:38px;min-height:38px;display:flex;align-items:center;justify-content:center";
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox","0 0 24 24");
  svg.setAttribute("width","21");
  svg.setAttribute("height","21");
  svg.setAttribute("fill","none");
  svg.setAttribute("stroke","currentColor");
  svg.setAttribute("stroke-linejoin","round");
  svg.setAttribute("stroke-width","1.7");
  svg.setAttribute("aria-hidden","true");
  const path = document.createElementNS(ns,"path");
  path.setAttribute("d","M10 2h4l.7 2.6 2.1 1.2 2.6-.7 2 3.5-1.9 1.9v3l1.9 1.9-2 3.5-2.6-.7-2.1 1.2L14 22h-4l-.7-2.6-2.1-1.2-2.6.7-2-3.5 1.9-1.9v-3L2.6 8.6l2-3.5 2.6.7 2.1-1.2Z M15.4 12a3.4 3.4 0 1 1-6.8 0 3.4 3.4 0 1 1 6.8 0Z");
  svg.append(path);
  button.append(svg);
  if (update) {
    const badge = svg.cloneNode(false);
    badge.style.cssText = "position:absolute;inset-inline-end:-5px;top:-5px;width:16px;height:16px;" +
      "border:2px solid #19171d;border-radius:50%;background:#c489ff;color:#190a27";
    badge.setAttribute("stroke-width","2.6");
    badge.setAttribute("stroke-linecap","round");
    const arrow = document.createElementNS(ns,"path");
    arrow.setAttribute("d","M12 5v10m-5-5 5 5 5-5M6 19h12");
    badge.append(arrow);
    button.append(badge);
  }
  root.append(style,button);
  document.body.append(host);
})(__LABEL__, __UPDATE__)
