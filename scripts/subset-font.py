# 把霞鹜文楷（25 MB）裁成程序里带的标题字体（几 MB）。
# 用法：python -I scripts/subset-font.py <官方 LXGWWenKai-Regular.ttf> assets/fonts/pb-hand.ttf
# 为什么裁：整份字体 25 MB，装进程序太大；常用字（GB2312 的 6763 个汉字 + 拉丁 + 标点）就够写标题，
#   缺的字 parley / 浏览器按字体列表的下一个（系统雅黑）补上，不会出豆腐块。
# 为什么改名：OFL 规定改过的版本不能再用保留名（"LXGW"、"霞鹜"），所以裁出来的叫 "PB Hand"。
# 依赖 fontTools（pip install fonttools）。只在换字体版本时跑一次，产物提交进仓库。
import sys

from fontTools import subset
from fontTools.ttLib import TTFont

FAMILY = "PB Hand"


def chars():
    out = set(range(0x20, 0x7F)) | set(range(0xA0, 0x180))  # ASCII、拉丁补充
    out |= set(range(0x2000, 0x2070)) | set(range(0x2190, 0x2200))  # 常用标点、箭头
    out |= set(range(0x2460, 0x24FF)) | set(range(0x25A0, 0x2700))  # 圈码、几何形状、杂项符号
    out |= set(range(0x3000, 0x3040)) | set(range(0xFF00, 0xFFF0))  # 中文标点、全角
    for hi in range(0xA1, 0xF8):  # GB2312 全部码位：区 A1–F7、位 A1–FE
        for lo in range(0xA1, 0xFF):
            try:
                out.add(ord(bytes([hi, lo]).decode("gb2312")))
            except UnicodeDecodeError:
                pass
    return out


def main(src, dst):
    font = TTFont(src)
    opts = subset.Options()
    opts.layout_features = ["*"]
    opts.name_IDs = ["*"]
    opts.notdef_outline = True
    s = subset.Subsetter(opts)
    s.populate(unicodes=chars())
    s.subset(font)
    names = {1: FAMILY, 16: FAMILY, 4: f"{FAMILY} Regular", 3: "PBHand-Regular", 6: "PBHand-Regular"}
    for rec in font["name"].names:
        if rec.nameID in names:
            rec.string = names[rec.nameID]
    font.save(dst)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
