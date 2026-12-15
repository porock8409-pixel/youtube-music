"""YouTube Music Lite 앱 아이콘 (0.3.7) — 주인이 정한 YouTube Music 로고(Electron 판과 같은 것):
빨간 원, 흰 고리, 흰 재생 삼각형. 비공개 개인 빌드용.

치수는 주인 이미지(512 px, 원 지름 464)에서 잰 비율을 원 반지름 R 기준으로 옮겼다:
  고리 바깥 0.5905R · 안쪽 0.519R, 삼각형 왼쪽 -0.194R · 꼭짓점 +0.315R · 반높이 0.293R (중심 기준).
한 곳(geometry)에서
  app.svg            원본(256 기준)
  app-small.svg      16~24 px용(고리를 굵혀 1.3 px 이상)
  app.ico            16, 20, 24, 32, 40, 48, 64, 256 (PNG 압축 항목)
  png/app-<n>.png    확인용 (app-256.png는 exe에 들어가는 예비 아이콘)
을 만든다. 래스터는 목표 크기의 16배로 그린 뒤 BOX로 줄여(LANCZOS의 테두리 번짐 없이) 작은 크기에서도 고리가 또렷하다.
실행: python make-icon.py (이 폴더에서)
"""
import os
import struct
from io import BytesIO

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = [16, 20, 24, 32, 40, 48, 64, 256]
RED = (255, 0, 0)
WHITE = (255, 255, 255)

# 원 반지름 R에 대한 비율 (주인 이미지에서 잼)
RING_OUT, RING_IN = 0.5905, 0.519
TRI_L, TRI_R, TRI_H = -0.194, 0.315, 0.293
# 작은 크기의 손맞춤 (px, 중심 기준): 고리 바깥, 고리 안쪽, 삼각형 왼쪽, 꼭짓점, 반높이
PIXEL_FIT = {16: (5.0, 4.0, -2.0, 3.0, 2.75), 20: (6.5, 5.0, -2.0, 3.6, 3.1)}


def geometry(size):
    """size px 캔버스의 도형(px 단위). 작은 크기는 고리 굵기를 최소 1.3 px로 키우고 그만큼 고리를 바깥으로 민다"""
    c = size / 2
    R = size * 0.484  # 원 가장자리와 캔버스 사이 약간의 여백 (256에서 약 4 px)
    ro, ri = RING_OUT * R, RING_IN * R
    tri_scale = 1.0
    min_ring = 1.3 if size <= 24 else (1.6 if size <= 48 else 0)
    if ro - ri < min_ring:
        mid = (ro + ri) / 2 + 0.04 * R  # 굵힌 고리가 삼각형을 누르지 않게 조금 바깥으로
        ro, ri = mid + min_ring / 2, mid - min_ring / 2
    if size <= 24:
        tri_scale = 1.08  # 고리 안 빈 공간이 줄지 않은 만큼 삼각형을 약간 키움
    tri = [(c + TRI_L * R * tri_scale, c - TRI_H * R * tri_scale),
           (c + TRI_L * R * tri_scale, c + TRI_H * R * tri_scale),
           (c + TRI_R * R * tri_scale, c)]
    if size in PIXEL_FIT:
        # 16·20 px는 고리 안팎과 삼각형 세로 변을 픽셀 경계에 맞춰 흐림 없이 (중심이 픽셀 경계라 정수 반지름 = 경계)
        ro, ri, l, a, h = PIXEL_FIT[size]
        tri = [(c + l, c - h), (c + l, c + h), (c + a, c)]
    return dict(c=c, R=R, ro=ro, ri=ri, tri=tri)


def svg(small=False):
    # 256 좌표계로 쓰되, small이면 16 px 도형을 256으로 늘린 것
    base = 16 if small else 256
    g = geometry(base)
    k = 256 / base
    c, R, ro, ri = g["c"] * k, g["R"] * k, g["ro"] * k, g["ri"] * k
    pts = " ".join(f"{x * k:.2f},{y * k:.2f}" for x, y in g["tri"])
    rm, rw = (ro + ri) / 2, ro - ri
    return "\n".join([
        '<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">',
        '  <!-- YouTube Music Lite (0.3.7) 아이콘 — 주인이 정한 YouTube Music 로고. make-icon.py가 만든다 — 직접 고치지 말 것 -->',
        f'  <circle cx="{c:.2f}" cy="{c:.2f}" r="{R:.2f}" fill="#ff0000"/>',
        f'  <circle cx="{c:.2f}" cy="{c:.2f}" r="{rm:.2f}" fill="none" stroke="#fff" stroke-width="{rw:.2f}"/>',
        f'  <polygon points="{pts}" fill="#fff"/>',
        "</svg>",
    ]) + "\n"


def raster(size):
    k = 16
    S = size * k
    g = geometry(size)
    sc = lambda v: v * k  # noqa: E731
    c = sc(g["c"])
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    def disc(r, fill):
        r = sc(r)
        d.ellipse([c - r, c - r, c + r, c + r], fill=fill)

    disc(g["R"], RED + (255,))
    disc(g["ro"], WHITE + (255,))
    disc(g["ri"], RED + (255,))
    d.polygon([(sc(x), sc(y)) for x, y in g["tri"]], fill=WHITE + (255,))
    # 알파를 미리 곱한 채 줄여야 가장자리가 검게 끼지 않는다
    small = img.convert("RGBa").resize((size, size), Image.BOX).convert("RGBA")
    return small


def write_ico(path, images):
    """PNG 항목으로 된 ICO (Windows Vista+). 작은 것부터 넣는다"""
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
        im = raster(n)
        im.save(os.path.join(HERE, "png", f"app-{n}.png"))
        images.append(im)
    write_ico(os.path.join(HERE, "app.ico"), images)
    print("ok", SIZES)


if __name__ == "__main__":
    main()
