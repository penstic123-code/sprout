# 程序图标：桌面色的纸片上一棵小芽（芽的线条和左上角字标旁的 [doodle.sprout] 是同一份路径）。
# 用法：python scripts/make-icon.py   → assets/icon/sprout.png（1024）、sprout-64.png（窗口）、sprout.ico（Windows）、sprout.icns（Mac）
# 只依赖 Pillow。颜色取主题的 desk / face / ink 和 lime 色板（这里写成算好的十六进制，改主题配色时一起改）。
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

S = 1024          # 画布
K = 4             # 超采样倍数，缩回去当抗锯齿
DESK = (243, 236, 223)   # desk  #F3ECDF：纸片外圈的桌面色（只用在阴影下）
FACE = (255, 253, 248)   # face  #FFFDF8：纸片
INK = (42, 39, 36)       # ink   #2A2724：芽的墨线
LEAF = (205, 226, 140)   # lime 色板的浅档：叶子平涂

def bez(p0, p1, p2, p3, n=48):
    return [tuple(((1-t)**3)*a + 3*((1-t)**2)*t*b + 3*(1-t)*(t**2)*c + (t**3)*d for a, b, c, d in zip(p0, p1, p2, p3)) for t in (i / n for i in range(n + 1))]

# [doodle.sprout] 的路径（24 格坐标）。
LEFT = bez((12, 13.5), (12, 9.8), (9.4, 7.6), (4.6, 7.6)) + bez((4.6, 7.6), (4.6, 11.8), (7.4, 13.5), (12, 13.5))
RIGHT = bez((12, 11), (12, 7.2), (14.2, 4.6), (19.4, 4.6)) + bez((19.4, 4.6), (19.4, 8.8), (16.6, 11), (12, 11))
STEM = [(12, 20.5), (12, 11)]

def render(margin=0.09, round_=0.2, grow=0.74, weight=1.15):
    """margin、round_、grow 是纸片边距、圆角、芽占纸片的比例（相对画布）；weight 是线宽（24 格里的格数）。"""
    W = S * K
    img = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    # 纸片：留出四周边距（Mac 图标的惯例），圆角，下面一层柔和的影子，没有描边。
    m, r = int(W * margin), int(W * round_)
    card = [m, m, W - m, W - m]
    shadow = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle([card[0], card[1] + W * 0.018, card[2], card[3] + W * 0.018], r, fill=(60, 45, 25, 70))
    img.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(W * 0.022)))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle(card, r, fill=FACE + (255,))
    # 芽：24 格的路径放进纸片中间，略往下坐。
    side = (card[2] - card[0]) * grow
    ox, oy = W / 2 - side / 2, W / 2 - side / 2 + W * 0.02
    f = lambda pts: [(ox + x / 24 * side, oy + y / 24 * side) for x, y in pts]
    lw = int(side / 24 * weight)
    for leaf in (LEFT, RIGHT):
        d.polygon(f(leaf), fill=LEAF + (255,))
        d.line(f(leaf) + [f(leaf)[0]], fill=INK + (255,), width=lw, joint="curve")
    d.line(f(STEM), fill=INK + (255,), width=lw)
    for x, y in f([STEM[0]]):
        d.ellipse([x - lw / 2, y - lw / 2, x + lw / 2, y + lw / 2], fill=INK + (255,))
    return img.resize((S, S), Image.LANCZOS)

def main():
    out = Path(__file__).resolve().parent.parent / "assets" / "icon"
    out.mkdir(parents=True, exist_ok=True)
    img = render()
    img.save(out / "sprout.png")
    # 窗口图标（程序运行时设给窗口，任务栏 / Alt+Tab 用）：64 像素就够。
    img.resize((64, 64), Image.LANCZOS).save(out / "sprout-64.png")
    # 小尺寸（任务栏、文件列表）：纸片几乎铺满、芽放大、线加粗，不然 16 像素里看不清。
    small = render(margin=0.02, round_=0.18, grow=0.9, weight=1.9)
    frames = [(small if s <= 32 else img).resize((s, s), Image.LANCZOS) for s in (16, 24, 32, 48, 64, 128, 256)]
    frames[-1].save(out / "sprout.ico", sizes=[f.size for f in frames], append_images=frames[:-1])
    img.save(out / "sprout.icns")
    print("已写入", out)

if __name__ == "__main__":
    main()
