// The theme toggle, theme-matched screenshots and demo video, the release details from
// /latest.json, questions opened by links to them, and the copy button. The page works without any of it.
(function () {
  "use strict";

  var root = document.documentElement;
  var systemDark = window.matchMedia("(prefers-color-scheme: dark)");

  function theme() {
    var t = root.getAttribute("data-theme");
    if (t === "light" || t === "dark") return t;
    return systemDark.matches ? "dark" : "light";
  }

  // Each <source data-scheme> applies only in its theme; data-base keeps any other condition
  // (such as a narrow screen). Without this script the media queries follow the system.
  function applyPictures() {
    var t = theme();
    var sources = document.querySelectorAll("source[data-scheme]");
    for (var i = 0; i < sources.length; i++) {
      var s = sources[i];
      s.media = s.getAttribute("data-scheme") === t ? s.getAttribute("data-base") || "all" : "not all";
    }
  }

  var toggle = document.querySelector(".theme-toggle");

  function applyLabel() {
    if (toggle) toggle.setAttribute("aria-label", theme() === "dark" ? "Switch to light theme" : "Switch to dark theme");
  }

  function store(value) {
    try {
      if (value) localStorage.setItem("gg-theme", value);
      else localStorage.removeItem("gg-theme");
    } catch (e) {}
  }

  if (toggle) {
    toggle.addEventListener("click", function () {
      var next = theme() === "dark" ? "light" : "dark";
      // Picking what the system already shows goes back to following the system.
      if (next === (systemDark.matches ? "dark" : "light")) {
        root.removeAttribute("data-theme");
        store(null);
      } else {
        root.setAttribute("data-theme", next);
        store(next);
      }
      applyPictures();
      applyLabel();
      applyDemo();
    });
  }

  systemDark.addEventListener("change", function () {
    applyPictures();
    applyLabel();
    applyDemo();
  });

  // The demo video (home page): /video/demo-<theme>.mp4, with its poster
  // /video/demo-<theme>.webp. It plays muted and looped while it is on screen, unless the
  // visitor prefers reduced motion (then it waits for its Play button) or paused it. Without
  // this script the video keeps the browser's own controls.
  var demo = document.querySelector(".demo");
  var video = demo && demo.querySelector("video");
  var demoSrc = null;
  var userPaused = false; // paused with the button: stays paused when scrolled back to
  var visible = false;
  var reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  function demoButton(name) {
    return demo.querySelector('[data-demo="' + name + '"]');
  }

  function demoState() {
    var playing = !video.paused;
    demo.classList.toggle("is-playing", playing);
    demo.classList.toggle("is-muted", video.muted);
    var play = demoButton("play");
    play.setAttribute("aria-label", playing ? "Pause the demo" : "Play the demo");
    play.title = playing ? "Pause" : "Play";
    var sound = demoButton("sound");
    sound.setAttribute("aria-label", video.muted ? "Turn the sound on" : "Turn the sound off");
    sound.title = video.muted ? "Sound on" : "Sound off";
  }

  function demoPlay() {
    var p = video.play();
    // Autoplay refused (a browser setting, a saver mode): offer the Play button instead. An
    // AbortError is only a newer load (a theme switch) taking over; that one plays on.
    if (p && p.catch) {
      p.catch(function (e) {
        if (e && e.name === "AbortError") return;
        if (video.paused) showPlayButton(true);
      });
    }
  }

  function showPlayButton(show) {
    demo.querySelector(".demo-play").hidden = !show;
    demo.querySelector(".demo-controls").hidden = show;
  }

  function wantsAutoplay() {
    return visible && !userPaused && !reduceMotion.matches;
  }

  // The file for the current theme. A switch keeps the place and whether it was playing.
  function applyDemo() {
    if (!video) return;
    var t = theme();
    var src = "/video/demo-" + t + ".mp4";
    video.poster = "/video/demo-" + t + ".webp";
    if (src === demoSrc) return;
    var at = demoSrc ? video.currentTime : 0;
    var wasPlaying = demoSrc ? !video.paused : false;
    demoSrc = src;
    video.src = src;
    video.load(); // now, so that a play() below belongs to the new file
    if (at > 0) {
      video.addEventListener("loadedmetadata", function seek() {
        video.removeEventListener("loadedmetadata", seek);
        try {
          video.currentTime = video.duration ? at % video.duration : at;
        } catch (e) {}
      });
    }
    if (wasPlaying || wantsAutoplay()) demoPlay();
  }

  if (video) {
    // The script takes over: its own controls, one file chosen by theme.
    video.removeAttribute("controls");
    var sources = video.querySelectorAll("source");
    for (var k = 0; k < sources.length; k++) video.removeChild(sources[k]);
    demo.classList.add("has-script");
    showPlayButton(reduceMotion.matches);

    video.addEventListener("play", demoState);
    video.addEventListener("pause", demoState);
    video.addEventListener("volumechange", demoState);
    // No file (or one the browser cannot play): the poster stays, without controls.
    video.addEventListener("error", function () {
      demo.classList.add("is-broken");
      demo.querySelector(".demo-play").hidden = true;
      demo.querySelector(".demo-controls").hidden = true;
    });

    demoButton("play").addEventListener("click", function () {
      if (video.paused) {
        userPaused = false;
        demoPlay();
      } else {
        userPaused = true;
        video.pause();
      }
    });
    demoButton("sound").addEventListener("click", function () {
      video.muted = !video.muted;
      if (!video.muted && video.paused) {
        userPaused = false;
        demoPlay();
      }
    });
    demo.querySelector(".demo-play").addEventListener("click", function () {
      userPaused = false;
      showPlayButton(false);
      demoPlay();
      demoButton("play").focus();
    });

    reduceMotion.addEventListener("change", function () {
      if (reduceMotion.matches && !video.paused) video.pause();
      if (reduceMotion.matches && video.paused) showPlayButton(true);
    });

    // Plays while at least a fifth of it is on screen; pauses when scrolled away.
    if ("IntersectionObserver" in window) {
      new IntersectionObserver(
        function (entries) {
          visible = entries[entries.length - 1].intersectionRatio >= 0.2;
          if (wantsAutoplay() && video.paused) demoPlay();
          else if (!visible && !video.paused) video.pause();
        },
        { threshold: [0, 0.2] },
      ).observe(demo);
    } else {
      visible = true;
    }
    applyDemo();
    demoState();
  }

  applyPictures();
  applyLabel();

  // Release details. A release script rewrites /latest.json; the HTML holds the same values as
  // a fallback.
  function setAll(name, fn) {
    var els = document.querySelectorAll('[data-latest="' + name + '"]');
    for (var i = 0; i < els.length; i++) fn(els[i]);
  }

  // Only a page that shows release details asks for them (the changelog shows none).
  var wantsLatest = document.querySelector("[data-latest]");
  (wantsLatest ? fetch("/latest.json", { cache: "no-cache" }) : Promise.resolve(null))
    .then(function (r) {
      return r && r.ok ? r.json() : null;
    })
    .then(function (d) {
      if (!d) return;
      if (typeof d.version === "string" && d.version) {
        setAll("version", function (el) {
          el.textContent = d.version;
        });
      }
      if (typeof d.file === "string" && /^[\w.-]+$/.test(d.file)) {
        var link = document.getElementById("download");
        if (link) link.setAttribute("href", "/download/" + d.file);
      }
      if (typeof d.sizeMb === "number" && d.sizeMb > 0) {
        var mb = (Math.round(d.sizeMb * 10) / 10).toString();
        setAll("size", function (el) {
          el.textContent = mb + " MB";
          el.hidden = false;
        });
        setAll("size-number", function (el) {
          el.textContent = mb;
        });
      }
      if (typeof d.sha256 === "string" && /^[0-9a-f]{64}$/i.test(d.sha256)) {
        setAll("sha256", function (el) {
          el.textContent = d.sha256.toLowerCase();
        });
        setAll("sha", function (el) {
          el.hidden = false;
        });
      }
    })
    .catch(function () {});

  // A link to a question (a closed <details>) opens it.
  function openDetails(id) {
    var el = id && document.getElementById(id);
    if (el && el.tagName === "DETAILS") el.open = true;
  }
  document.addEventListener("click", function (e) {
    var a = e.target.closest && e.target.closest('a[href^="#"]');
    if (a) openDetails(a.getAttribute("href").slice(1));
  });
  window.addEventListener("hashchange", function () {
    openDetails(location.hash.slice(1));
  });
  openDetails(location.hash.slice(1));

  // Copy buttons: data-copy names the element whose text is copied.
  document.addEventListener("click", function (e) {
    var btn = e.target.closest && e.target.closest("button[data-copy]");
    if (!btn || !navigator.clipboard) return;
    var src = document.getElementById(btn.getAttribute("data-copy"));
    if (!src) return;
    navigator.clipboard.writeText(src.textContent).then(function () {
      btn.textContent = "Copied";
      setTimeout(function () {
        btn.textContent = "Copy";
      }, 1600);
    });
  });
})();
