# 扫描版：把中文画成 200dpi 灰度图，存成只有图片、没有文字层的 PDF
import sys
from PIL import Image, ImageDraw, ImageFont
img = Image.new("L", (1654, 2339), 255)
d = ImageDraw.Draw(img); f = ImageFont.truetype(r"C:\Windows\Fonts\simsun.ttc", 56)
for i, t in enumerate(["扫描版：床前明月光，", "疑是地上霜。2026"]): d.text((160, 200 + i*90), t, font=f, fill=0)
img.save(sys.argv[1], "PDF", resolution=200)
