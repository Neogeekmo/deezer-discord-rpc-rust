// Executed inside the hidden lyrics WebView with synthetic songs and network.
(() => {
  const check = (ok,name) => { if (!ok) throw Error(name); };
  const music = {...song,playing:false};
  const reply = result => receiveLyrics({id:song.id,version:generation,result});
  const json = data => new Response(JSON.stringify(data));
  const test = async () => {
    let queries = 0;
    window.fetch = async () => { queries++; throw Error("unexpected lookup"); };
    const location = {origin:"https://www.deezer.com"};
    const dzPlayer = {
      getPlayerType:() => "track", getMediaType:() => "song", isPlaying:() => true,
      getPosition:() => null, getDuration:() => 0,
      getCurrentSong:() => ({SNG_ID:"42",SNG_TITLE:"Nuit claire",ART_NAME:"Lou",DURATION:"224"})
    };
    const sample = __PLAYER__;
    check(sample.track_id === "42" && sample.position_ms === null && sample.duration === 224,"buffering");
    const start = fetch => { __DEEZER__ };
    start(async (url,options) => {
      if (url.startsWith("https://auth.deezer.com/") && options.credentials === "include")
        return json({jwt:"test"});
      if (url !== "https://pipe.deezer.com/api" || JSON.parse(options.body).variables.trackId !== "42" ||
          options.headers.Authorization !== "Bearer test") throw Error();
      return json({data:{track:{lyrics:{synchronizedWordByWordLines:[
        {start:0,end:2000,words:[{start:0,end:500,word:"Un"},{start:1000,end:2000,word:"deux"}]},
        {start:2000,end:3000,words:[{start:2000,end:3000,word:"Trois"}]}
      ]}}}});
    });
    await new Promise(resolve => setTimeout(resolve,30));
    const state = window[Symbol.for("deezer-discord-rpc.lyrics")];
    check(state.read("43",7) === null && state.read("42",6) === null,"stale query");
    const data = state.read("42",7);
    check(data?.lines?.length === 2 && !JSON.stringify(data).includes("test"),"Deezer response");
    now({...music,id:"42",position:null,duration:null,album:""});
    const first = generation;
    reply(data);
    check(source === "Deezer" && !queries,"Deezer first, before clock");
    now({...music,id:"42",position:1500});
    check(generation === first && $("line").textContent === "Un deux" && words[1].fill === 50,"karaoke");
    now({...song,position:null});
    check(words[1].fill === 50 && generation === first,"transient clock loss");
    now({...song,position:2500});
    check($("line").textContent === "Trois","seek");
    $("karaoke").click();
    check(!words.length && !karaoke(),"classic");
    now(music);
    receiveLyrics({id:"42",version:first,result:data});
    check(!source && waiting,"stale Deezer data");
    const list = new DataTransfer();
    list.items.add(new File(["[offset:+500]\n[00:00][00:12.3]Un\n[01:27.45]<b>Deux</b>\n[01:30.00]Trois"],"test.lrc"));
    $("file").files = list.files;
    await $("file").onchange();
    reply(data);
    check($("line").textContent === "<b>Deux</b>" && !$("line").children.length && lines.length === 4,"file");
    adjust(4000);
    check($("line").textContent === "Un","offset");
    const enhanced = parseLrc("[offset:100]\n[00:02.00]<00:02.00>Une <00:02.30>ligne<00:03.00>");
    check(enhanced[0].lyric === "Une ligne" && enhanced[0].words[1].ms === 2200 &&
      enhanced[0].words[1].end === 2900,"enhanced LRC");
    now({...music,position:0});
    adjust(-4000);
    display(enhanced,"LRC");
    check($("line").textContent === "Une ligne" && $("before").textContent.includes("0:02"),"intro");
    now(null);
    check(!lines.length && !$("line").textContent,"clear");
    now({...music,album:"",artist:"Lou Rivage, Alice",position:1000});
    $("karaoke").click();
    window.fetch = async (url,opt) => {
      queries++;
      if (!url.startsWith("https://lrclib.net/api/") || opt.credentials !== "omit") throw Error();
      if (url.includes("/get?")) return new Response("",{status:404});
      const base = {trackName:music.title, artistName:music.artist, duration:music.duration};
      return json([
        {...base,artistName:"Cover",syncedLyrics:"[00:00]Wrong artist"},
        {...base,duration:20,syncedLyrics:"[00:00]Wrong duration"},
        {...base,syncedLyrics:"[00:00]Un et deux\n[00:03]Trois"}
      ]);
    };
    await reply({plain:"Texte"});
    check(source === "LRCLIB" && queries === 2 && words.length === 3 && $("line").textContent === "Un et deux","search");
    let finish;
    window.fetch = () => new Promise(resolve => { finish = resolve; });
    now({...music,id:"2"});
    const late = reply({});
    now({...music,id:"3"});
    $("remote").click();
    await reply({plain:"<b>Texte</b>"});
    finish(json({syncedLyrics:"[00:00]Old"}));
    await late;
    check(source === "Deezer" && !$("plain").hidden && $("plain").textContent === "<b>Texte</b>" &&
      !$("plain").children.length && $("sync").hidden,"plain, offline and stale network response");
    now({...music,id:"4",song:false});
    check(!waiting && !request && !source,"private tracks");
    now({...music,id:"5"});
    $("remote").click();
    window.fetch = async () => json({plainLyrics:"Plain words"});
    await reply({});
    check(source === "LRCLIB" && $("plain").textContent === "Plain words","plain fallback");
    now({...music,id:"6"});
    window.fetch = async () => new Response("",{status:404});
    await reply({error:true});
    check(retryTimer && !source,"retry after transient failure");
    now({...music,id:"7"});
    await reply({});
    check(!retryTimer && !$("again").hidden && statusKey === "notFound","cancel retry on skip");
    $("again").click();
    check(waiting && statusKey === "deezerSearch","manual retry");
    now(null);
  };
  test().then(() => { window.lyricsTestResult = true; })
    .catch(e => { window.lyricsTestResult = String(e); })
    .finally(() => post("control","show"));
  return true;
})()
