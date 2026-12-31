"use strict";

const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
const one = (selector, parent = document) => parent.querySelector(selector);
const all = (selector, parent = document) => Array.from(parent.querySelectorAll(selector));

// Keep the source GIF out of the DOM while paused or offscreen. A frozen
// frame is inexpensive and the next playback starts at the beginning.
function makePlayer(box) {
  const video = one("video", box);
  const img = one("img", box);
  const poster = img?.src;
  const button = one(".toggle", box);
  let canvas;
  if (!video) {
    canvas = document.createElement("canvas");
    canvas.hidden = true;
    canvas.setAttribute("aria-hidden", "true");
    box.append(canvas);
  }
  let running = false, userPaused = false, visible = false;

  function status(value) {
    running = value;
    button.setAttribute("aria-label", value ? "暂停演示" : "播放演示");
    one("use", button).setAttribute("href", value ? "#pause" : "#play");
  }

  function play() {
    if (running) return;
    status(true);
    if (video) {
      video.play().catch(() => {
        // A scroll can cancel an in-flight play(). Keep a newer play intact.
        if (video.paused) status(false);
      });
      return;
    }
    img.src = box.dataset.movie;
    img.hidden = false;
    canvas.hidden = true;
  }

  function pause() {
    if (!running) return;
    if (video) {
      video.pause();
      status(false);
      return;
    }
    if (img.complete && img.naturalWidth) {
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      canvas.getContext("2d").drawImage(img, 0, 0);
      canvas.hidden = false;
      img.hidden = true;
    }
    img.src = poster;
    status(false);
  }

  function update() {
    if (!visible || document.hidden || box.closest("[hidden]")) pause();
    else if (!userPaused && !motion.matches) play();
  }
  const observer = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting && entry.intersectionRatio > 0.1;
    update();
  }, { threshold: [0, 0.11] });
  observer.observe(box);
  document.addEventListener("visibilitychange", update);
  motion.addEventListener("change", () => motion.matches ? pause() : update());
  button.addEventListener("click", () => {
    userPaused = running;
    if (running) pause(); else play();
  });
  box.classList.add("ready");
  if (video) {
    // On unsupported codecs or failed requests, keep the static illustration.
    const fallback = () => {
      observer.disconnect();
      visible = false;
      pause();
      box.classList.remove("ready");
      const still = document.createElement("img");
      still.src = video.poster;
      still.alt = video.getAttribute("aria-label");
      video.replaceWith(still);
    };
    video.addEventListener("error", fallback, {once:true});
    if (video.error) fallback();
    return;
  }
  return function choose(name, description) {
    pause();
    box.dataset.movie = name;
    img.alt = description;
    userPaused = false;
    play();
  };
}

function enableTabs(section) {
  const nav = one(".tabs", section);
  const tabs = all("a", nav);
  const panels = all("[data-panel]", section);
  nav.setAttribute("role", "tablist");
  function select(n) {
    tabs.forEach((link, i) => {
      link.setAttribute("aria-selected", i === n);
      link.tabIndex = i === n ? 0 : -1;
      panels[i].hidden = i !== n;
    });
  }
  tabs.forEach((link, i) => {
    const panel = panels[i];
    link.id = panel.id + "-tab";
    link.setAttribute("role", "tab");
    link.setAttribute("aria-controls", panel.id);
    panel.setAttribute("role", "tabpanel");
    panel.setAttribute("aria-labelledby", link.id);
    link.addEventListener("click", event => {
      event.preventDefault();
      select(i);
    });
    link.addEventListener("keydown", event => {
      const index = { Home: 0, End: tabs.length - 1, ArrowRight: i + 1, ArrowLeft: i - 1, " ": i }[event.key];
      if (index === undefined) return;
      event.preventDefault();
      const n = (index + tabs.length) % tabs.length;
      select(n);
      tabs[n].focus();
    });
  });
  function route() {
    const current = tabs.findIndex(link => link.hash === location.hash);
    if (current !== -1) select(current);
  }
  select(0);
  route();
  window.addEventListener("hashchange", route);
}

function enableDemo() {
  const choose = makePlayer(one("#chase .player"));
  all(".player").filter(box => !box.closest("#chase")).forEach(makePlayer);
  const choices = all(".choices button");
  const hint = one("#chase .hint");
  const hints = [
    hint.innerHTML,
    '左侧是 v0.8.0，右侧是 v0.9.0 的墨团。<a href="cat-motion.mp4">播放 60 帧完整对照视频</a>，继续看折返与伸懒腰。',
    "<kbd>Ctrl + Alt + 1</kbd> 临时切换到激光追逐，按 <kbd>Ctrl + Alt + 0</kbd> 回到普通跟随。",
    "<kbd>Ctrl + Alt + 2</kbd> 切换鱼群追饵，按 <kbd>Ctrl + Alt + 0</kbd> 回到普通跟随。",
    "在「追赶规则」选「完整」，追赶途中在空白处双击提速，连击四次打开传送门。"
  ];
  choices.forEach((button, i) => button.addEventListener("click", () => {
    choices.forEach(opt => opt.setAttribute("aria-pressed", opt === button));
    hint.innerHTML = hints[i];
    choose(button.dataset.src, button.textContent + "的桌面渲染演示");
  }));
}

function enableViewer() {
  const dialog = one("#preview");
  if (!dialog.showModal) return;
  const image = one("img", dialog);
  all("[data-zoom]").forEach(link => link.addEventListener("click", event => {
    if (event.ctrlKey || event.shiftKey || event.metaKey || event.altKey) return;
    event.preventDefault();
    image.alt = one("img", link)?.alt || link.textContent;
    image.src = link.href;
    dialog.setAttribute("aria-label", image.alt);
    dialog.showModal();
  }));
  dialog.addEventListener("click", event => {
    if (event.target === dialog) dialog.close();
  });
  dialog.addEventListener("close", () => image.removeAttribute("src"));
}

all("[data-tabs]").forEach(enableTabs);
enableDemo();
enableViewer();
