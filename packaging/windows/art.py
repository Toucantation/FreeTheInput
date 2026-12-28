"""Makes the pictures on the Windows installers' screens (.bmp, next to this file).

    pip install playwright && python packaging/windows/art.py

Drawn with the app's own fonts and colors in Chrome. The setup .exe shows its
pictures at half this size or more, depending on the screen's scaling; the
.msi needs exact sizes.
"""

import io
import pathlib

from PIL import Image
from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
CSS = (HERE / "../../ui/styles.css").resolve().as_uri()
MARK = '<span class="brand-mark"><span>FT<b>I</b></span><i></i></span>'
WORD = '<span class="brand-word"><b>Free</b><span>The</span><em>Input</em></span>'
KEYS = "".join(
    f'<i style="left:{x}px;top:{y}px;width:{w}px"{" class=on" if on else ""}></i>'
    for x, y, w, on in [
        (0, 0, 30, 0), (36, 0, 30, 0), (72, 0, 30, 1), (108, 0, 30, 0), (144, 0, 30, 0),
        (-14, 36, 30, 0), (22, 36, 30, 0), (58, 36, 30, 0), (94, 36, 30, 0), (130, 36, 30, 0), (166, 36, 30, 0),
        (-4, 72, 42, 0), (44, 72, 90, 0), (140, 72, 42, 0),
    ]
)
SIDE = f"""<div class="side"><div class="glow"></div>{MARK}<div class="w">{WORD}</div>
<p>Your mouse.<br>Your keyboard.<br>Your rules.</p><div class="keys">{KEYS}</div></div>"""
STYLE = """
html,body{margin:0;background:transparent;overflow:hidden}
.side{position:absolute;left:0;top:0;width:164px;height:100%;background:#0D0F14;overflow:hidden}
.side .brand-mark{position:absolute;left:20px;top:26px;--sidebar:#0D0F14}
.side .w{position:absolute;left:20px;top:84px}
.side .brand-word{font-size:20px}
.side p{position:absolute;left:20px;top:116px;margin:0;font-size:11.5px;line-height:17px;color:#A7B0C0}
.glow{position:absolute;left:-60px;bottom:-90px;width:280px;height:240px;background:radial-gradient(closest-side,rgba(198,244,50,.20),transparent)}
.keys{position:absolute;left:6px;bottom:118px;transform:rotate(-14deg)}
.keys i{position:absolute;height:30px;box-sizing:border-box;border-radius:6px;background:#1A2130;border:1px solid #2B3447;border-bottom-width:3px}
.keys i.on{background:#C6F432;border-color:#C6F432}
.head{position:absolute;right:0;top:0;height:100%;display:flex;align-items:center;justify-content:flex-end;gap:8px;padding-right:12px;width:100%;box-sizing:border-box}
.head .brand-mark{width:34px;height:34px;border-radius:9px;background:#0D0F14;border-color:#0D0F14}
.head .brand-mark span{font-size:13px}.head .brand-mark i{display:none}
"""
# name, width, height, how much larger it's drawn, what's on it
PICTURES = [
    ("sidebar", 164, 314, 2, SIDE),
    ("header", 150, 57, 2, f'<div class="head">{MARK}</div>'),
    ("msi-dialog", 493, 312, 1, SIDE),
    ("msi-banner", 493, 58, 1, f'<div class="head">{MARK}</div>'),
]

with sync_playwright() as p:
    browser = p.chromium.launch(channel="chrome", args=["--no-sandbox", "--allow-file-access-from-files"])
    for name, w, h, scale, body in PICTURES:
        page = browser.new_page(viewport={"width": w, "height": h}, device_scale_factor=scale)
        html = HERE / "art.tmp.html"
        html.write_text(f'<!doctype html><link rel=stylesheet href="{CSS}"><style>{STYLE}</style><body style="background:#fff">{body}', encoding="utf-8")
        page.goto(html.as_uri())
        page.wait_for_timeout(300)
        Image.open(io.BytesIO(page.screenshot())).convert("RGB").save(HERE / f"{name}.bmp")
        page.close()
        html.unlink()
    browser.close()
