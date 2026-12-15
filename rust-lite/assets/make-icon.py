"""YouTube Music Lite 앱 아이콘 (0.3.6) — 원본 도안: 보라·남색 둥근 사각형 위 흰 8분음표 + 소리 물결 두 줄.
YouTube / YouTube Music 로고(빨간 원·재생 삼각형)를 흉내 내지 않는다.

한 곳(아래 SHAPES)에 정의한 도형으로
  app.svg            원본(256 기준, 큰 크기용 도형)
  app.ico            16, 20, 24, 32, 40, 48, 64, 256 (PNG 압축 항목)
  png/app-<n>.png    확인용
을 만든다. 16~24 px은 선을 굵히고 물결을 빼서(작은 크기용 도형) 흐려지지 않게 한다.
래스터는 PIL로 8배 크게 그린 뒤 줄인다(LANCZOS). 실행: python make-icon.py (이 폴더에서)
"""
import math
import os
import struct
from io import BytesIO

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = [16, 20, 24, 32, 40, 48, 64, 256]
TOP, BOTTOM = (0x7B, 0x5C, 0xFF), (0x2E, 0x2A, 0x9E)  # 보라 → 남색 (밝은·어두운 작업 표시줄 둘 다 대비)
WHITE = (255, 255, 255)


def bezier(p0, p1, p2, p3, n=24):
    pts = []
    for i in range(n + 1):
        t = i / n
        a, b, c, d = (1 - t) ** 3, 3 * (1 - t) ** 2 * t, 3 * (1 - t) * t ** 2, t ** 3
        pts.append((a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0], a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1]))
    return pts


def shapes(small):
    """256 좌표계의 도형 목록. small=True면 16~24 px용(굵게, 물결 없음)"""
    s = {}
    s["bg"] = dict(x=8, y=8, w=240, h=240, r=56) if not small else dict(x=4, y=4, w=248, h=248, r=60)
    if not small:
        s["head"] = dict(cx=100, cy=182, rx=40, ry=30, rot=-22)
        s["stem"] = dict(x=122, y=52, w=20, h=134)
        s["flag"] = [(142, 52), (176, 64), (200, 90), (196, 132), (190, 112), (172, 98), (142, 96)]  # 두 곡선의 조절점
        # 오른쪽 소리 물결 두 줄 (원호, 굵기 14)
        s["waves"] = [dict(cx=140, cy=164, r=r, a0=-32, a1=32, w=14) for r in (68, 94)]
    else:
        s["head"] = dict(cx=96, cy=180, rx=52, ry=40, rot=-22)
        s["stem"] = dict(x=118, y=40, w=34, h=146)
        s["flag"] = [(152, 40), (192, 56), (220, 90), (212, 144), (204, 118), (184, 104), (152, 104)]
        s["waves"] = []
    return s


def flag_path(f):
    a = bezier(f[0], f[1], f[2], f[3])
    b = bezier(f[3], f[4], f[5], f[6])
    return a + b[1:]


def svg(small=False):
    s = shapes(small)
    bg, hd, st, f = s["bg"], s["head"], s["stem"], s["flag"]
    out = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">',
        '  <!-- YouTube Music Lite (0.3.6) 원본 아이콘. make-icon.py가 만든다 — 직접 고치지 말고 make-icon.py를 고칠 것 -->',
        '  <defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="#{TOP[0]:02x}{TOP[1]:02x}{TOP[2]:02x}"/>'
        f'<stop offset="1" stop-color="#{BOTTOM[0]:02x}{BOTTOM[1]:02x}{BOTTOM[2]:02x}"/></linearGradient></defs>',
        f'  <rect x="{bg["x"]}" y="{bg["y"]}" width="{bg["w"]}" height="{bg["h"]}" rx="{bg["r"]}" fill="url(#g)"/>',
        f'  <ellipse cx="{hd["cx"]}" cy="{hd["cy"]}" rx="{hd["rx"]}" ry="{hd["ry"]}" transform="rotate({hd["rot"]} {hd["cx"]} {hd["cy"]})" fill="#fff"/>',
        f'  <rect x="{st["x"]}" y="{st["y"]}" width="{st["w"]}" height="{st["h"]}" fill="#fff"/>',
        f'  <path d="M{f[0][0]},{f[0][1]} C{f[1][0]},{f[1][1]} {f[2][0]},{f[2][1]} {f[3][0]},{f[3][1]} C{f[4][0]},{f[4][1]} {f[5][0]},{f[5][1]} {f[6][0]},{f[6][1]} Z" fill="#fff"/>',
    ]
    for wv in s["waves"]:
        a0, a1 = math.radians(wv["a0"]), math.radians(wv["a1"])
        x0, y0 = wv["cx"] + wv["r"] * math.cos(a0), wv["cy"] + wv["r"] * math.sin(a0)
        x1, y1 = wv["cx"] + wv["r"] * math.cos(a1), wv["cy"] + wv["r"] * math.sin(a1)
        out.append(f'  <path d="M{x0:.1f},{y0:.1f} A{wv["r"]},{wv["r"]} 0 0 1 {x1:.1f},{y1:.1f}" fill="none" stroke="#fff" stroke-opacity="0.85" stroke-width="{wv["w"]}" stroke-linecap="round"/>')
    out.append("</svg>")
    return "\n".join(out) + "\n"


def raster(size, small):
    k = 8
    S = 256 * k
    s = shapes(small)
    sc = lambda v: v * k  # noqa: E731
    # 배경: 세로 그라데이션을 둥근 사각형 가면으로
    grad = Image.new("RGBA", (S, S))
    gd = ImageDraw.Draw(grad)
    for y in range(S):
        t = y / (S - 1)
        gd.line([(0, y), (S, y)], fill=tuple(round(TOP[i] + (BOTTOM[i] - TOP[i]) * t) for i in range(3)) + (255,))
    mask = Image.new("L", (S, S), 0)
    bg = s["bg"]
    ImageDraw.Draw(mask).rounded_rectangle([sc(bg["x"]), sc(bg["y"]), sc(bg["x"] + bg["w"]), sc(bg["y"] + bg["h"])], radius=sc(bg["r"]), fill=255)
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    img.paste(grad, (0, 0), mask)
    # 음표
    fg = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(fg)
    hd = s["head"]
    head = Image.new("L", (S, S), 0)
    ImageDraw.Draw(head).ellipse([sc(hd["cx"] - hd["rx"]), sc(hd["cy"] - hd["ry"]), sc(hd["cx"] + hd["rx"]), sc(hd["cy"] + hd["ry"])], fill=255)
    head = head.rotate(-hd["rot"], center=(sc(hd["cx"]), sc(hd["cy"])), resample=Image.BICUBIC)  # SVG rotate(-22)은 반시계 → PIL은 반대 부호
    fg.paste(255, (0, 0), head)
    st = s["stem"]
    d.rectangle([sc(st["x"]), sc(st["y"]), sc(st["x"] + st["w"]) - 1, sc(st["y"] + st["h"]) - 1], fill=255)
    d.polygon([(sc(x), sc(y)) for x, y in flag_path(s["flag"])], fill=255)
    white = Image.new("RGBA", (S, S), WHITE + (255,))
    img.paste(white, (0, 0), fg)
    for wv in s["waves"]:
        wl = Image.new("L", (S, S), 0)
        r = wv["r"]
        # PIL의 arc 굵기는 상자 안쪽으로 그려진다 → 반지름 + 굵기/2 상자로 그려 선 가운데가 r에 오게
        ro = r + wv["w"] / 2
        ImageDraw.Draw(wl).arc([sc(wv["cx"] - ro), sc(wv["cy"] - ro), sc(wv["cx"] + ro), sc(wv["cy"] + ro)], wv["a0"], wv["a1"], fill=round(255 * 0.85), width=sc(wv["w"]))
        # 둥근 끝
        for a in (wv["a0"], wv["a1"]):
            x, y = wv["cx"] + r * math.cos(math.radians(a)), wv["cy"] + r * math.sin(math.radians(a))
            ImageDraw.Draw(wl).ellipse([sc(x - wv["w"] / 2), sc(y - wv["w"] / 2), sc(x + wv["w"] / 2), sc(y + wv["w"] / 2)], fill=round(255 * 0.85))
        img.paste(white, (0, 0), wl)
    return img.resize((size, size), Image.LANCZOS)


def write_ico(path, images):
    """PNG 항목으로 된 ICO (Windows Vista+). 큰 것부터 아니라 작은 것부터 넣는다"""
    blobs = []
    for im in images:
        b = BytesIO()
        im.save(b, "PNG")
        blobs.append(b.getvalue())
    head = struct.pack("<HHH", 0, 1, len(images))
    off = 6 + 16 * len(images)
    dirs = b""
    for im, blob in zip(images, blobs):
        w = im.width if im.width < 256 else 0
        dirs += struct.pack("<BBBBHHII", w, w, 0, 0, 1, 32, len(blob), off)
        off += len(blob)
    with open(path, "wb") as f:
        f.write(head + dirs + b"".join(blobs))


def main():
    with open(os.path.join(HERE, "app.svg"), "w", encoding="utf-8", newline="\n") as f:
        f.write(svg(False))
    with open(os.path.join(HERE, "app-small.svg"), "w", encoding="utf-8", newline="\n") as f:
        f.write(svg(True))
    os.makedirs(os.path.join(HERE, "png"), exist_ok=True)
    images = []
    for n in SIZES:
        im = raster(n, small=n <= 24)
        im.save(os.path.join(HERE, "png", f"app-{n}.png"))
        images.append(im)
    write_ico(os.path.join(HERE, "app.ico"), images)
    print("ok", SIZES)


if __name__ == "__main__":
    main()
