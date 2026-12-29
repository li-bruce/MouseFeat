"use strict";

const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
const one = (selector, parent = document) => parent.querySelector(selector);
const all = (selector, parent = document) => Array.from(parent.querySelectorAll(selector));

// Follow the pointer within the illustration. Decode the 6 × 4 strip only
// after the first interaction. At rest the single full-resolution pose wins.
function enableMascot() {
  const area = one(".playground");
  const cat = one(".pet", area);
  const strip = one(".strip", area);
  const arrow = one(".cursor", area);
  const sheet = new Image();
  let loaded = false, started = 0, end = 0, frame = 0;
  let targetX = 0, targetY = 0, x = 0, y = 0, prev = 0;
  const duration = 680;

  function stop() {
    cancelAnimationFrame(frame);
    frame = end = prev = targetX = targetY = x = y = 0;
    cat.style.transform = arrow.style.transform = "";
    cat.classList.remove("playing");
    strip.style.backgroundImage = "";
  }

  function draw(now) {
    const phase = (Math.max(0, now - started) / duration) % 1;
    const active = now < end && !motion.matches;
    const blend = 1 - Math.exp(-Math.min(50, now - prev) / 86);
    prev = now;
    x += ((active ? targetX : 0) - x) * blend;
    y += ((active ? targetY : 0) - y) * blend;
    if (!active && Math.abs(x) + Math.abs(y) < 0.08) return stop();

    // Finish the current step even when the pointer has left.
    if (loaded && active) {
      const index = Math.floor(phase * 24);
      if (!cat.classList.contains("playing")) {
        strip.style.backgroundImage = 'url("site/pounce.png")';
        cat.classList.add("playing");
      }
      strip.style.backgroundPosition = (index % 6) * 20 + "% " + Math.floor(index / 6) * (100 / 3) + "%";
    } else {
      cat.classList.remove("playing");
      strip.style.backgroundImage = "";
      arrow.style.transform = "";
    }
    const lift = active ? 3.8 * Math.sin(phase * Math.PI) ** 2 : 0;
    cat.style.transform = "translate(" + x + "%," + (y - lift) + "%)";
    frame = requestAnimationFrame(draw);
  }

  function chase(event) {
    if (motion.matches) {
      arrow.style.transform = "rotate(12deg)";
      setTimeout(() => { arrow.style.transform = ""; }, 240);
      return;
    }
    if (!sheet.src) {
      sheet.onload = () => { loaded = true; };
      sheet.src = "site/pounce.png";
    }
    const now = performance.now();
    const rect = area.getBoundingClientRect();
    const keyboard = event.type === "click" && event.detail === 0;
    targetX = keyboard ? 4 : ((event.clientX - rect.x) / rect.width - 0.5) * 12;
    targetY = keyboard ? -3 : ((event.clientY - rect.y) / rect.height - 0.5) * 13;
    arrow.style.transform = "translate(" + targetX * 3.4 + "%," + targetY * 4 + "%)";
    if (!frame || now >= end) started = prev = now;
    end = started + Math.ceil((now - started + 180) / duration) * duration;
    if (!frame) frame = requestAnimationFrame(draw);
  }

  area.addEventListener("pointermove", event => {
    if (event.pointerType !== "touch" && !motion.matches) chase(event);
  });
  area.addEventListener("click", chase);
  document.addEventListener("visibilitychange", () => { if (document.hidden) stop(); });
  motion.addEventListener("change", stop);
}

// Keep the source GIF out of the DOM while paused or offscreen. A frozen
// frame is inexpensive and the next playback starts at the beginning.
function makePlayer(box) {
  const img = one("img", box);
  const poster = img.src;
  const button = one(".toggle", box);
  const canvas = document.createElement("canvas");
  canvas.hidden = true;
  canvas.setAttribute("aria-hidden", "true");
  box.append(canvas);
  let running = false, userPaused = false, visible = false;

  function status(value) {
    running = value;
    button.setAttribute("aria-label", value ? "暂停演示" : "播放演示");
    one("use", button).setAttribute("href", value ? "#pause" : "#play");
  }

  function play() {
    if (running) return;
    status(true);
    img.src = box.dataset.movie;
    img.hidden = false;
    canvas.hidden = true;
  }

  function pause() {
    if (!running) return;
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
    "<kbd>Ctrl + Alt + 1</kbd> 切换黑猫追激光，按 <kbd>Ctrl + Alt + 0</kbd> 回到普通跟随。",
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
enableMascot();
enableDemo();
enableViewer();
