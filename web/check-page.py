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


def wait_ready(page):
    assert page.goto(url, wait_until="domcontentloaded").status == 200
    assert "3D" in page.title() and "MouseFeat" in page.title()
    page.wait_for_selector('#playground[data-state="ready"]')
    page.locator(".cat").wait_for(state="visible")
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
    room = p.locator("#playground")
    stage = p.locator(".stage")
    area = stage.bounding_box()
    toolbar = p.locator(".toolbar").bounding_box()
    assert 0 <= toolbar["x"] and toolbar["x"] + toolbar["width"] <= w + 1
    capture(p, f"home-{w}")
    start = p.locator(".cat").get_attribute("style")
    if mobile:
        stage.tap(position={"x":40, "y":95})
    else:
        p.mouse.move(area["x"] + 40, area["y"] + 95, steps=6)
    p.locator("#playground.playing").wait_for()
    p.wait_for_function("old => document.querySelector('.cat').getAttribute('style')!==old", arg=start)
    stage.press("ArrowRight")
    stage.press("Space")
    assert "探爪" in p.locator(".play-status").inner_text()
    for tool, coat in [("ball", 1), ("wand", 2), ("laser", 0)]:
        p.locator(f'[data-tool="{tool}"]').click()
        p.locator(f'.target[data-toy="{tool}"]').wait_for(state="attached")
        p.locator(f'[data-coat="{coat}"]').click()
        assert p.locator(f'[data-coat="{coat}"]').get_attribute("aria-pressed") == "true"
    p.locator(".expand").click()
    p.locator("#playground.expanded").wait_for()
    assert abs(room.bounding_box()["width"] - w) < 2
    p.locator(".orbit").click()
    stage.press("ArrowLeft")
    p.wait_for_timeout(500)
    assert p.locator(".orbit").get_attribute("aria-pressed") == "true"
    a = stage.screenshot()
    p.mouse.move(w * .25, h * .32)
    p.mouse.down()
    p.mouse.move(w * .67, h * .32, steps=9)
    p.mouse.up()
    p.wait_for_timeout(400)
    assert a != stage.screenshot()
    capture(p, f"orbit-{w}")
    p.locator(".orbit").click()
    for code in [1,2,4,5,6,9,10,11,7]:
        p.locator(f'[data-action="{code}"]').click()
    assert p.locator('[data-action="7"]').inner_text() == "唤醒"
    p.wait_for_timeout(1400)
    capture(p, f"sleep-{w}")
    p.locator('[data-action="7"]').click()
    p.locator(".pause-cat").click()
    assert p.locator("#playground.paused").count() == 1
    p.wait_for_timeout(170)
    paused = stage.screenshot()
    p.wait_for_timeout(200)
    assert paused == stage.screenshot()
    p.locator(".pause-cat").click()
    p.keyboard.press("Escape")
    p.locator("#playground.expanded").wait_for(state="detached")
    p.locator("nav a[href='#demo']").click()
    for tab, movie in [("avoid","vault.gif"), ("rest","feline.gif"), ("chase","chase-3d.gif")]:
        p.locator(f".tabs a[href='#{tab}']").click()
        panel = p.locator(f"#{tab} .player")
        panel.scroll_into_view_if_needed()
        p.wait_for_function("([id,m])=>document.querySelector('#'+id+' .player img').src.endsWith(m)", arg=[tab,movie])
        panel.locator("img").evaluate("img=>img.decode()")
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
    for link in p.locator("#studios .shot").all():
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
    assert not errors, errors
    p.close()
    print(f"PASS {url} {w}x{h}: chase, toys, coats, orbit, actions, demos and guides")


def fallback(browser):
    p = browser.new_page(reduced_motion="reduce")
    p.add_init_script("Object.defineProperty(window,'Worker',{value:undefined})")
    wait_ready(p)
    assert p.locator("#playground.paused").count() == 1
    p.locator(".pause-cat").click()
    p.locator(".stage").press("Space")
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
    if not args.live:
        fallback(browser)
    browser.close()
