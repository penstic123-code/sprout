# 演示库"咖啡"卡的图（assets/demo/cup.png）：程序画的墨线插画，不取任何外部图片。
# 纸质编辑风（docs/design/visual-language.md）：纸白底、墨线有笔压（首尾收细）、只有一处朱红（杯碟，套色略错位）。
# 纸面的纹理用仓库里已有的扫描纸纹 assets/texture/paper-fiber.png（CC0，见 assets/texture/SOURCE.txt）。
# 用法：python scripts/gen-demo-cup.py   （要 Pillow、numpy；固定随机种子，重跑出同一张图）
import math
import pathlib

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = pathlib.Path(__file__).resolve().parent.parent
W, H, SS = 1280, 800, 3  # 输出尺寸、超采样倍数
rng = np.random.default_rng(7)

PAPER = np.array([0xF7, 0xF3, 0xEA], float)
INK = np.array([0x1A, 0x19, 0x17], float)
RED = np.array([0xD9, 0x2B, 0x21], float)


def canvas():
    return Image.new("L", (W * SS, H * SS), 0)


def stroke(img, pts, width, taper=0.35):
    """画的线：沿折线压一串圆，笔压中间重、两头收细，再带一点起伏。"""
    d = ImageDraw.Draw(img)
    pts = np.asarray(pts, float) * SS
    seg = np.hypot(*np.diff(pts, axis=0).T)
    total = seg.sum()
    n = max(2, int(total / 1.2))
    t = np.linspace(0, 1, n)
    cum = np.concatenate([[0], np.cumsum(seg)]) / total
    xs, ys = np.interp(t, cum, pts[:, 0]), np.interp(t, cum, pts[:, 1])
    wobble = 1 + 0.12 * np.sin(t * 9 + rng.uniform(0, 6)) + 0.05 * np.sin(t * 31)
    press = (1 - taper) + taper * np.sin(np.pi * t) ** 0.6
    for x, y, r in zip(xs, ys, width * SS / 2 * press * wobble):
        d.ellipse([x - r, y - r, x + r, y + r], fill=255)


def ellipse(cx, cy, rx, ry, a0=0, a1=360, n=200):
    a = np.radians(np.linspace(a0, a1, n))
    return np.stack([cx + rx * np.cos(a), cy + ry * np.sin(a)], 1)


def fill(img, pts):
    ImageDraw.Draw(img).polygon([(x * SS, y * SS) for x, y in pts], fill=255)


def down(img, blur=0.0):
    if blur:
        img = img.filter(ImageFilter.GaussianBlur(blur * SS))
    return np.asarray(img.resize((W, H), Image.LANCZOS), float) / 255


cx, cy = 700, 430  # 杯子偏右：画面的重心不在正中
ink, back, red, shade, shadow = canvas(), canvas(), canvas(), canvas(), canvas()

# 碟子：一块朱红的椭圆（套色错位 5px），墨线只勾前半圈和内圈
fill(red, ellipse(cx + 5, cy + 205, 300, 70))
stroke(back, ellipse(cx, cy + 200, 300, 70, 160, 380), 5.0)
stroke(back, ellipse(cx, cy + 190, 170, 34, 10, 170), 3.0)
fill(shadow, ellipse(cx + 30, cy + 228, 320, 62))

# 杯身：上口椭圆、两侧向下收、底部圆弧
top, rx, ry, bottom, brx = cy - 150, 190, 42, cy + 175, 130
left = [(cx - rx, top), (cx - rx + 8, top + 120), (cx - brx - 22, bottom - 60), (cx - brx, bottom)]
right = [(cx + rx, top), (cx + rx - 8, top + 120), (cx + brx + 22, bottom - 60), (cx + brx, bottom)]


def smooth(p, n=60):
    p = np.asarray(p, float)
    t = np.linspace(0, 1, n)[:, None]
    # 三次贝塞尔：四个控制点
    return (1 - t) ** 3 * p[0] + 3 * (1 - t) ** 2 * t * p[1] + 3 * (1 - t) * t**2 * p[2] + t**3 * p[3]


# 杯身是不透明的瓷：先铺一块纸色，挡住后面的碟子
body = canvas()
fill(body, np.concatenate([ellipse(cx, top, rx, ry, 180, 360), smooth(right), ellipse(cx, bottom - 4, brx, 22, 0, 180), smooth(left)[::-1]]))
stroke(ink, smooth(left), 6.0)
stroke(ink, smooth(right), 6.5)
stroke(ink, ellipse(cx, bottom - 4, brx, 22, 10, 170), 5.5)
stroke(ink, ellipse(cx, top, rx, ry), 5.0, taper=0.15)
# 咖啡面：口沿里一圈墨，留一道高光
fill(ink, ellipse(cx, top + 6, rx - 16, ry - 12))
hl = canvas()
stroke(hl, ellipse(cx - 30, top + 2, 110, 14, 200, 290), 5.0)

# 把手：右侧一个耳朵形的环
stroke(ink, smooth([(cx + rx - 4, top + 40), (cx + rx + 120, top + 10), (cx + rx + 110, top + 170), (cx + rx - 20, top + 200)]), 6.0)
stroke(ink, smooth([(cx + rx - 5, top + 75), (cx + rx + 70, top + 60), (cx + rx + 65, top + 150), (cx + rx - 14, top + 165)]), 3.5)

# 右侧排线：几笔斜的细线当暗部
for i in range(9):
    x = cx + 70 + i * 13
    y0 = top + 70 + i * 6
    stroke(shade, [(x, y0), (x - 20, y0 + 150 - i * 9)], 2.2, taper=0.6)

# 热气：三缕细线
for k, dx in enumerate((-70, 0, 70)):
    ys = np.linspace(top - 40, top - 250 + k * 25, 60)
    xs = cx + dx + 18 * np.sin((ys - ys[0]) / 38 + k)
    stroke(ink, np.stack([xs, ys], 1), 2.6, taper=0.85)

# 合成：纸色 → 影子 → 红 → 碟子的线 → 杯身挡住后面 → 排线 → 墨；纸纹压在最上面，让颜料"吃进"纸里
fiber = Image.open(ROOT / "assets/texture/paper-fiber.png").convert("L")
tex = np.asarray(fiber.resize((W, H)), float) / 255
img = np.tile(PAPER, (H, W, 1))
mix = lambda a, c: img * (1 - a[..., None]) + c * a[..., None]
img = mix(down(shadow, 18) * 0.10, INK)
img = mix(down(red) * (0.88 + 0.12 * tex), RED)
img = mix(down(back) * (0.9 + 0.1 * tex), INK)
img = mix(down(body), PAPER)
img = mix(down(shade) * 0.55, INK)
img = mix(np.clip(down(ink) - down(hl) * 0.9, 0, 1) * (0.9 + 0.1 * tex), INK)
img *= (0.96 + 0.04 * tex)[..., None]
out = ROOT / "assets/demo/cup.png"
Image.fromarray(np.clip(img, 0, 255).astype(np.uint8)).save(out, optimize=True)
print(out)
