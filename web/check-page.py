"""Smoke-test the public page (Python 3, Playwright with Chromium).

Run from the repository root. Add --live to test the published GitHub Pages
site. Local mode also exercises a missing worker and an interrupted download.
"""
import argparse
import functools
import http.server
from pathlib import Path
import threading

from playwright.sync_api import sync_playwright

parser = argparse.ArgumentParser()
parser.add_argument("--live", action="store_true")
parser.add_argument("--shots", type=Path)
args = parser.parse_args()
if args.shots:
    args.shots.mkdir(parents=True, exist_ok=True)

class Handler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

url = "https://liblog.vip/MouseFeat/"
if not args.live:
    server = http.server.ThreadingHTTPServer(
        ("127.0.0.1", 0), functools.partial(Handler, directory="docs"))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}/"


def capture(page, name):
    if args.shots:
        page.screenshot(path=args.shots / f"{name}.png")


def wait_ready(page, show=True):
    assert page.goto(url, wait_until="domcontentloaded").status == 200
    assert "3D" in page.title() and "MouseFeat" in page.title()
    page.wait_for_selector('#playground[data-state="ready"]')
    if show:
        page.wait_for_selector(".stage.running .cat")
        assert page.locator(".poster").is_hidden()


def exercise(browser, w, h):
    mobile = w < 600
    p = browser.new_page(viewport={"width":w, "height":h}, is_mobile=mobile, has_touch=mobile)
    p.set_default_timeout(35000 if args.live else 10000)
    errors = []
    p.on("pageerror", lambda ex: errors.append(str(ex)))
    p.on("console", lambda m: errors.append(m.text[:150]) if m.type in {"error", "warning"} else None)
    p.on("response", lambda r: errors.append((r.status, r.url)) if r.status >= 400 else None)
    wait_ready(p)
    assert p.evaluate("document.documentElement.scrollWidth <= innerWidth")
    release = p.locator(".edition a").first.get_attribute("href").replace("/tag/", "/download/")
    primary = p.locator("a.download").evaluate_all("links => links.map(link => link.href)")
    assert primary == [f"{release}/MouseFeat.exe"] * 2
    for asset in ("MouseFeat.exe.sha256", "MouseFeat-Setup-x64.exe", "MouseFeat-Windows-x64.zip", "SHA256SUMS.txt"):
        assert p.locator(f'a[href="{release}/{asset}"]').count() > 0
    room = p.locator("#playground")
    field = p.locator(".field")
    capture(p, f"home-{w}")
    p.locator(".pause-show").click()
    p.wait_for_timeout(100)
    hero = p.locator(".stage .cat").get_attribute("style")
    if mobile:
        p.touchscreen.tap(11, h * .28)
    else:
        p.mouse.move(11, h * .28)
    p.wait_for_selector("#playground.playing .cat")
    p.wait_for_function("() => document.querySelector('.field .cat').style.width")
    assert p.locator(".stage .cat").get_attribute("style") == hero
    assert field.bounding_box()["height"] == h
    assert field.evaluate("e=>getComputedStyle(e).pointerEvents") == "none"
    p.locator(".pause-show").click()
    p.locator(".try").click()
    assert p.locator(".controller").is_visible()
    p.keyboard.press("Escape")
    p.locator("nav a[href='#playground']").click()
    toolbar = p.locator(".toolbar").bounding_box()
    assert 0 <= toolbar["x"] and toolbar["x"] + toolbar["width"] <= w + 1
    assert p.locator(".controller").evaluate("e=>e.scrollWidth<=e.clientWidth")
    # Calibrate only this actor, with no writes to the user's desktop.
    assert p.locator(".quiet-ring").is_hidden()
    p.locator("#guide").check()
    p.locator("#radius").fill("6")
    assert p.locator(".radius-control output").inner_text() == "6"
    p.locator(".quiet-ring").wait_for()
    p.wait_for_function("() => parseFloat(document.querySelector('.quiet-ring').style.width) < 25")
    capture(p, f"panel-{w}")
    p.locator("#radius").fill("11")
    p.locator("#guide").uncheck()
    assert p.locator(".quiet-ring").is_hidden()
    for tool, coat in [("ball", 1), ("wand", 2), ("laser", 0)]:
        p.locator(f'[data-tool="{tool}"]').click()
        p.locator(f'.field .target[data-toy="{tool}"]').wait_for(state="attached")
        p.locator(f'[data-coat="{coat}"]').click()
        assert p.locator(f'[data-coat="{coat}"]').get_attribute("aria-pressed") == "true"
    for code in [20,1,2,3,4,5,6,9,10,11,12,7]:
        p.locator(f'[data-action="{code}"]').click()
        if code == 20:
            assert "注视指针" in p.locator(".play-status").inner_text()
    assert p.locator('[data-action="7"]').inner_text() == "唤醒"
    p.locator('[data-action="7"]').click()
    p.locator(".expand").click()
    p.locator("#playground.expanded").wait_for()
    assert abs(room.bounding_box()["width"] - w) < 2
    field.press("ArrowRight")
    field.press("Space")
    assert "探爪" in p.locator(".play-status").inner_text()
    p.locator(".orbit").click()
    field.press("ArrowLeft")
    p.wait_for_timeout(500)
    assert p.locator(".orbit").get_attribute("aria-pressed") == "true"
    a = field.screenshot()
    p.mouse.move(w * .25, h * .32)
    p.mouse.down()
    p.mouse.move(w * .67, h * .32, steps=9)
    p.mouse.up()
    p.wait_for_timeout(400)
    assert a != field.screenshot()
    capture(p, f"orbit-{w}")
    p.locator(".orbit").click()
    p.locator('[data-action="7"]').click()
    p.wait_for_timeout(1400)
    capture(p, f"sleep-{w}")
    p.locator('[data-action="7"]').click()
    p.locator("#playground .pause-cat").click()
    assert p.locator("#playground.paused").count() == 1
    p.wait_for_timeout(170)
    paused = field.screenshot()
    p.wait_for_timeout(200)
    assert paused == field.screenshot()
    p.locator("#playground .pause-cat").click()
    p.keyboard.press("Escape")
    p.locator("#playground.expanded").wait_for(state="detached")
    p.keyboard.press("Escape")
    assert p.locator(".controller").is_hidden()
    p.locator("nav a[href='#demo']").click()
    p.locator(".tabs a[href='#hide']").click()
    film = p.locator("#hide video")
    film.scroll_into_view_if_needed()
    p.wait_for_function("document.querySelector('#hide video')?.currentTime > 0.08")
    p.locator("#hide .toggle").click()
    at = film.evaluate("v => v.currentTime")
    p.wait_for_timeout(180)
    assert film.evaluate("v => v.paused && v.currentTime") == at
    capture(p, f"hide-{w}")
    p.locator("#hide .toggle").click()
    p.wait_for_function("t => document.querySelector('#hide video').currentTime > t", arg=at)
    for tab, movie in [("avoid","vault.gif"), ("rest","feline.gif"), ("chase","chase-3d.gif")]:
        p.locator(f".tabs a[href='#{tab}']").click()
        panel = p.locator(f"#{tab} .player")
        panel.scroll_into_view_if_needed()
        p.wait_for_function("([id,m])=>document.querySelector('#'+id+' .player img').src.endsWith(m)", arg=[tab,movie])
        panel.locator("img").evaluate("img=>img.decode()")
        assert film.evaluate("v=>v.paused")
        panel.locator(".toggle").click()
        assert panel.locator("canvas").is_visible()
        panel.locator(".toggle").click()
    for option in p.locator("#chase .choices button").all():
        option.click()
        p.locator("#chase img").evaluate("img=>img.decode()")
        assert option.get_attribute("data-src") in p.locator("#chase img").get_attribute("src")
    p.locator(".tabs a[href='#library']").click()
    p.locator("#library img").evaluate("img=>img.decode()")
    p.locator("nav a[href='#studios']").click()
    for tab in ["behaviors", "joints", "coat", "activities", "assist"]:
        p.locator(f"#studios a[href='#{tab}']").click()
        link = p.locator(f"#{tab} .shot")
        assert link.is_visible() and p.locator("#studios .shot:visible").count() == 1
        link.locator("img").evaluate("img=>img.decode()")
        if tab == "joints":
            capture(p, f"workshop-{w}")
        link.click()
        p.locator("dialog[open] img").evaluate("img=>img.decode()")
        p.keyboard.press("Escape")
    for tab in ["sprites","model"]:
        p.locator(f"a[href='#{tab}']").click()
        p.locator(f"#{tab} img").first.evaluate("img=>img.decode()")
    p.locator("a[href='dog-demo.gif']").click()
    p.locator("dialog[open] img").evaluate("img=>img.decode()")
    p.keyboard.press("Escape")
    p.locator(".sequence summary").click()
    assert p.locator(".sequence table").is_visible()
    p.locator("nav a[href='#faq']").click()
    p.locator(".answers summary").first.click()
    assert p.locator(".answers details[open]").count() == 1
    assert p.evaluate("document.documentElement.scrollWidth <= innerWidth+1")
    p.evaluate("window.scrollTo(0,document.documentElement.scrollHeight)")
    p.wait_for_timeout(200)
    assert p.locator(".stage").bounding_box()["y"] < -100
    if mobile:
        p.touchscreen.tap(10, h * .46)
    else:
        p.mouse.move(10, h * .46)
    p.wait_for_function("() => document.querySelector('.field .cat').getBoundingClientRect().left + document.querySelector('.field .cat').getBoundingClientRect().width/2 < 135")
    capture(p, f"footer-{w}")
    p.locator(".summon").click()
    p.locator(".pin").click()
    assert room.evaluate("e=>e.classList.contains('pinned')")
    p.locator(".pin").click()
    p.locator(".mute").click()
    assert field.evaluate("e=>getComputedStyle(e).opacity") == "0"
    p.locator(".mute").click()
    assert field.evaluate("e=>getComputedStyle(e).opacity") == "1"
    assert not errors, errors
    p.close()
    print(f"PASS {url} {w}x{h}: chase, toys, coats, orbit, actions, demos and guides")


def page_gestures(browser):
    p = browser.new_page(viewport={"width":1440, "height":920})
    p.set_default_timeout(35000 if args.live else 10000)
    # Observe actual Worker results without changing the simulation.
    p.add_init_script("""
      window.track = {page:0, hero:0, codes:[], max:{}, last:{}};
      window.Worker = class extends Worker {
        constructor(...args) {
          super(...args);
          this.addEventListener("message", ({data})=>{
            if (!("speed" in data)) return;
            if (!this.play) {track.hero++; return}
            track.page++;
            track.last=data;
            for (const k of ["speed","boost","portal","grip","dizzy","pass","nap"])
              track.max[k] = Math.max(track.max[k] || 0, data[k]);
          });
        }
        postMessage(data, ...rest) {
          if ("gestures" in data) {
            this.play=true;
            if (data.command) track.codes.push(data.command);
            if (track.park) track.park.push([data.x,data.y,
              !!document.querySelector("#playground.reading"), data.lift || 0]);
          }
          return super.postMessage(data,...rest);
        }
      };
    """)
    errors = []
    p.on("pageerror", lambda ex: errors.append(str(ex)))
    wait_ready(p)
    mouse = p.mouse
    wait = p.wait_for_function
    def seen(cmd):
        wait("n => track.codes.includes(n)", arg=cmd)
    # When the head is outside both safe margins, turning the spine
    # must not move the entire canvas. Check the DOM, not just Motion.
    def anchor():
        return p.locator(".field .cat").evaluate("""cat => {
          const b = cat.getBoundingClientRect();
          return [b.left + b.width/2, b.top + b.height/2];
        }""")
    mouse.move(22, 22)
    wait("track.page > 2")
    wait("track.last.quietRadius && !track.last.busy")
    planted = anchor()
    spine = p.evaluate("track.last.spine")
    # A glance now moves the head without steering the spine. Check both
    # that planted pose and a real turn which changes the facing.
    p.locator('[data-action="12"]').evaluate("button=>button.click()")
    wait("track.codes.includes(12) && track.last.busy")
    wait("!track.last.busy")
    assert max(abs(a-b) for a,b in zip(planted, anchor())) < .02
    p.locator('[data-action="3"]').evaluate("button=>button.click()")
    wait("s => track.last.busy && Math.abs(track.last.spine-s) > .24", arg=spine)
    turned = anchor()
    assert max(abs(a-b) for a,b in zip(planted, turned)) < .02, (planted, turned)
    wait("!track.last.busy")
    # The subsequent wheel test must observe its own command.
    p.evaluate("track.codes.length = 0")
    mouse.move(22, 430)
    wait("track.last.speed > 50")
    wait("track.last.quietRadius && !track.last.busy")
    base = p.evaluate("[track.last.x, track.last.y]")
    mouse.move(33, 426)
    wait("track.last.tracking")
    wait("!track.last.tracking")
    # The last inertial step may round by one ULP in the worker. Keep the
    # tolerance far below a subpixel and still reject any new action.
    assert p.evaluate("""([x,y]) => Math.hypot(track.last.x-x, track.last.y-y) < 1e-10
                        && !track.last.busy""", base)
    mouse.move(22, 430)
    mouse.click(22, 430)
    seen(1)
    mouse.wheel(0, 630)
    seen(3)
    wait("scrollY > 500")
    p.wait_for_timeout(1350)
    mouse.wheel(0, -140)
    seen(2)
    wait("scrollY < 560")
    p.wait_for_timeout(1300)
    mouse.move(1404, 430)
    wait("track.last.speed>100")
    mouse.dblclick(1404, 430)
    seen(13)
    wait("track.max.boost > .15")
    mouse.dblclick(1404, 430)
    seen(14)
    wait("track.max.portal > .9 && track.last.portal === 0")
    p.wait_for_timeout(420)
    mouse.dblclick(1404, 430)
    seen(6)
    p.wait_for_timeout(450)
    mouse.down()
    seen(7)
    mouse.up()
    wait("track.last.nap === 1")
    p.wait_for_timeout(170)
    start = p.evaluate("track.page")
    # A shaky hand should not wake the cat, restart its drawing loop
    # or send another action. Deliberate motion outside the area should.
    for dx, dy in [(5, 3), (-6, 2), (2, -4), (-4, -5), (0, 0)]:
        mouse.move(1404 + dx, 430 + dy)
        p.wait_for_timeout(65)
    assert p.evaluate("track.page") == start
    assert p.evaluate("track.last.nap === 1 && !track.codes.includes(8)")
    # At this viewport a world unit is 1440 / 810 CSS px. Cross the
    # inner 11-unit circle repeatedly, with no spurious wake-up.
    for _ in range(4):
        mouse.move(1382, 430)
        p.wait_for_timeout(52)
        mouse.move(1392, 430)
        p.wait_for_timeout(65)
    assert p.evaluate("track.last.nap === 1 && !track.codes.includes(8)")
    mouse.move(1382, 430)
    seen(8)
    mouse.move(1404, 470)
    mouse.down()
    for y in range(480, 760, 30):
        mouse.move(1404, y)
        p.wait_for_timeout(30)
    mouse.up()
    seen(17)
    seen(19)
    wait("track.max.grip>.6 && track.last.grip<.05")
    # A long hold can become a drag without an intervening release.
    start = p.evaluate("track.codes.length")
    mouse.down()
    wait("document.querySelector('#playground.resting')")
    for y in range(720, 460, -24):
        mouse.move(1404, y)
        p.wait_for_timeout(30)
    wait("track.last.grip>.75")
    assert not p.locator("#playground.resting").count()
    mouse.up()
    wait("track.last.grip<.05")
    assert p.evaluate("n=>track.codes.slice(n)", start) == [7, 17, 19]
    mouse.click(1404, 720, button="middle", click_count=2)
    seen(15)
    p.wait_for_timeout(250)
    before = p.evaluate("[track.last.x,track.last.y,track.codes.length]")
    mouse.move(23, 260)
    mouse.click(23, 260)
    mouse.wheel(0, 500)
    p.wait_for_timeout(650)
    assert p.evaluate("([x,y,n])=>Math.hypot(track.last.x-x,track.last.y-y)<.1 && track.codes.length===n", before)
    wait("n=>track.codes.length>n", arg=before[2])
    assert p.evaluate("[4,5,6,9,10,11,12].includes(track.codes.at(-1))")
    mouse.click(23, 260, click_count=3)
    seen(16)
    # Park by the first paragraph, then move to the opposite margin.
    p.locator(".tabs a[href='#avoid']").click()
    p.locator("#demo").evaluate("el=>el.scrollIntoView()")
    p.wait_for_timeout(400)
    b = p.locator("#avoid p").first.bounding_box()
    mouse.move(b["x"]+.43*b["width"],b["y"]+.4*b["height"])
    p.wait_for_selector("#playground.reading")
    wait("track.last.speed<1 && !track.last.busy")
    p.wait_for_function("Number(document.querySelector('.field .cat').style.opacity) > .9")
    # The nearest clear corner can be on either side. Drive across the
    # paragraph from the actual landing, including after a slow resume.
    landed = p.locator(".field .cat").bounding_box()
    center = landed["x"] + landed["width"] / 2
    assert center < b["x"] or center > b["x"] + b["width"]
    across = b["x"] - 180 if center > b["x"] else 1428
    capture(p, "reading")
    # Browsing the edge of a line must not alternate between two targets.
    # Include long enough pauses to catch dwell-based re-parking, and a
    # tiny scroll to exercise the approach direction after a remeasure.
    p.evaluate("track.park=[]")
    for dx in [-3, 2, -2, 3, -4, 1]:
        mouse.move(b["x"]+dx, b["y"]+.4*b["height"])
        p.wait_for_timeout(115 if dx != -2 else 315)
    mouse.move(b["x"]-3, b["y"]+.4*b["height"])
    for dy in [3, -3]:
        p.evaluate("y=>scrollBy({top:y,behavior:'instant'})", dy)
        p.wait_for_timeout(415)
    assert p.evaluate("""() => {
      const samples = track.park;
      track.park = null;
      return samples.length > 8 && samples.every(([x,y,reading,lift])=>
        reading && !lift && Math.hypot(x-samples[0][0],y-samples[0][1]) < .01);
    }""")
    count = p.evaluate("track.hero")
    mouse.move(across, b["y"]+b["height"]-6)
    p.wait_for_selector("#playground.vaulting")
    p.wait_for_timeout(460)
    capture(p, "jump")
    p.wait_for_selector("#playground.vaulting", state="detached")
    assert p.evaluate("track.hero") == count
    assert not errors, errors
    print("PASS full page, scroll, gestures, sleep, pin, vault, hero culling",p.evaluate("track.codes"))
    p.close()


def fallback(browser):
    p = browser.new_page(reduced_motion="reduce")
    p.add_init_script("Object.defineProperty(window,'Worker',{value:undefined})")
    wait_ready(p, show=False)
    assert p.locator(".poster").is_visible()
    assert p.locator("#playground.paused").count() == 1
    film = p.locator("#hide video")
    film.scroll_into_view_if_needed()
    assert film.evaluate("v => v.paused && v.currentTime === 0")
    p.route("**/site/folder.mp4", lambda route: route.abort())
    p.locator("#hide .toggle").click()
    p.locator("#hide img").evaluate("img => img.decode()")
    assert p.locator("#hide .toggle").is_hidden()
    p.evaluate("window.scrollTo({top:0,behavior:'instant'})")
    p.locator(".mute").click()
    p.locator(".summon").click()
    p.locator('[data-action="1"]').click()
    assert "探爪" in p.locator(".play-status").inner_text()
    p.close()
    p = browser.new_page()
    p.route("**/ink.wasm*", lambda route: route.abort())
    p.goto(url, wait_until="domcontentloaded")
    p.wait_for_selector("#playground[data-state='failed']")
    assert p.locator(".poster").is_visible()
    p.unroute("**/ink.wasm*")
    p.locator(".fallback button").click()
    p.wait_for_selector("#playground[data-state='ready']")
    p.close()
    print("PASS reduced motion, no worker, blocked Wasm and retry")


with sync_playwright() as playwright:
    browser = playwright.chromium.launch(headless=True)
    for size in [(1440, 920), (390, 844), (820, 900), (320, 718)]:
        exercise(browser, *size)
    page_gestures(browser)
    if not args.live:
        fallback(browser)
    browser.close()
