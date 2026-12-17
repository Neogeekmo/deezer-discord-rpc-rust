// Runs in the mini player's own WebView, with no Deezer session.
(() => {
  const check = (ok, name) => { if (!ok) throw Error(name); };
  const range = $("position");
  const input = seconds => {
    range.dispatchEvent(new PointerEvent("pointerdown", {bubbles:true, isPrimary:true}));
    range.value = seconds;
    range.dispatchEvent(new Event("input"));
  };
  try {
    check($("miniTitle").textContent === "Nuit claire" && !range.disabled, "timed song");
    check($("playIcon").getAttribute("href") === "#pause" && range.value >= 87, "playing");
    check(getComputedStyle(document.body).backgroundColor === "rgba(0, 0, 0, 0)", "transparent body");
    check($("miniMinimize").ariaLabel && $("miniClose").ariaLabel, "window labels");
    now({...song, playing:false});
    check($("playIcon").getAttribute("href") === "#play", "paused");
    input(132);
    now({...song, position:88000});
    check($("time").textContent === "2:12" && $("remaining").textContent === "−1:32", "scrub");
    range.dispatchEvent(new Event("change"));
    check(song.position === 132000, "commit");
    input(44);
    range.dispatchEvent(new PointerEvent("pointercancel"));
    check(range.valueAsNumber === 132, "cancel");
    input(55);
    now({...song, id:"2", title:"L".repeat(120), position:5000});
    range.dispatchEvent(new Event("change"));
    check(range.valueAsNumber === 5 && $("miniTitle").title === song.title, "track change");
    now({...song, song:false});
    check(range.disabled && !$("timeline").hidden, "read-only timeline");
    now({...song, position:null, duration:null});
    check($("timeline").hidden, "live stream");
    now(null);
    check($("miniTitle").textContent === t("idle") && $("ambient").hidden, "idle");
    return true;
  } catch (error) {
    return error.message;
  }
})()
