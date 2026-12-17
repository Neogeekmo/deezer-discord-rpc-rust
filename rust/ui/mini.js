const mini = $("mini");
const slider = $("position");
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");
let scrubbing = false;
let scrubId;

mini.onpointerdown = event => {
  if (event.isPrimary && event.button === 0 && !event.target.closest("button, input:enabled")) {
    post("drag");
  }
};
$("miniMinimize").onclick = () => post("minimize");
$("miniClose").onclick = () => post("close");
document.onkeydown = event => {
  if (event.key === "Escape") post("close");
  if (event.code === "Space" && !event.repeat && !event.target.closest("button")) {
    event.preventDefault();
    post("control", "play");
  }
};

function updateMini(changed) {
  mini.classList.toggle("idle", !song);
  for (const [id, label] of [["miniTitle", song?.title || t("idle")], ["miniArtist", song ? song.artist : t("start")]]) {
    const el = $(id);
    if (el.textContent !== label) {
      el.textContent = label;
      el.title = el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight ? label : "";
    }
  }
  artwork("miniArt", song?.cover);
  const ambient = $("ambient");
  if (ambient.getAttribute("src") !== (song?.cover || null)) {
    ambient.hidden = true;
    ambient.onload = () => { ambient.hidden = false; };
    if (song?.cover) ambient.src = song.cover;
    else ambient.removeAttribute("src");
  }
  mini.classList.toggle("playing", !!song?.playing);
  $("playIcon").setAttribute("href", song?.playing ? "#pause" : "#play");
  const timed = song?.position != null && !!song.duration;
  show("timeline", timed);
  slider.disabled = !timed || !song?.song;
  if (changed || slider.disabled) scrubbing = false;
  if (timed) slider.max = song.duration;
  if (changed && song && !reducedMotion.matches) {
    mini.querySelector(".miniInfo").animate(
      [{opacity: .45, transform: "translateY(2px)"}, {opacity: 1, transform: "none"}],
      {duration: 190, easing: "ease-out"}
    );
  }
}

function tickMini() {
  if ($("timeline").hidden) return;
  const elapsed = scrubbing ? slider.valueAsNumber : position() / 1000;
  if (!scrubbing) slider.value = Math.floor(elapsed);
  slider.style.setProperty("--played", (100 * elapsed / song.duration) + "%");
  slider.setAttribute("aria-valuetext", time(elapsed) + " / " + time(song.duration));
  text("time", time(elapsed));
  text("remaining", "−" + time(song.duration - Math.floor(elapsed)));
}

// Keep samples from moving the thumb under the pointer. Commit only on release
// (or a keyboard change), and never apply a gesture to the next song.
slider.onpointerdown = slider.onkeydown = () => { scrubId = song?.id; };
slider.oninput = () => {
  scrubbing = scrubId === song?.id && !slider.disabled;
  tickMini();
};
slider.onchange = () => {
  if (scrubbing && scrubId === song?.id) {
    const seconds = Math.min(slider.valueAsNumber, song.duration - 1);
    post("seek", {id: scrubId, seconds});
    song.position = seconds * 1000;
    sampled = performance.now();
  }
  scrubbing = false;
  tickMini();
};
slider.onpointercancel = () => {
  scrubbing = false;
  tickMini();
};
