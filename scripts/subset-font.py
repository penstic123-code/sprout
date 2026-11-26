# 把官方字体裁成程序里带的常用字版（几 MB）。
# 用法：python scripts/subset-font.py <官方字体> <产物> <新族名> <字重名>
#   界面楷体：<LXGWWenKai-Regular.ttf> assets/fonts/pb-kai.ttf "PB Kai" Regular
#             <LXGWWenKai-Medium.ttf>  assets/fonts/pb-kai-medium.ttf "PB Kai" Medium（v1.530 官方 release 的两份）
#   正文宋体：<NotoSerifSC-Regular.otf> assets/fonts/pb-serif.otf "PB Serif" Regular（SemiBold 同样一份）
# 为什么裁：整份字体 25 MB，装进程序太大；常用字（GB2312 的 6763 个汉字 + 拉丁 + 标点）就够写标题，
#   缺的字 parley / 浏览器按字体列表的下一个（系统雅黑）补上，不会出豆腐块。
# 为什么改名：OFL 规定改过的版本不能再用保留名（"LXGW"、"霞鹜"；思源 / Noto 宋体的 "Source"），裁出来的统一叫 "PB …"，
#   也免得和用户电脑上装的完整版同名、按名字找错文件。
# 官方字体放仓库外的临时目录（不可信下载），所以不加 -I（-I 会让 fontTools 找不到用户目录里的包时失败）；脚本自己所在目录里没有同名模块。
# 依赖 fontTools（pip install fonttools）。只在换字体版本时跑一次，产物提交进仓库。
import sys

from fontTools import subset
from fontTools.ttLib import TTFont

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


def main(src, dst, family, style):
    font = TTFont(src)
    opts = subset.Options()
    opts.layout_features = ["*"]
    opts.name_IDs = ["*"]
    opts.notdef_outline = True
    s = subset.Subsetter(opts)
    s.populate(unicodes=chars())
    s.subset(font)
    ps = f"{family.replace(' ', '')}-{style}"
    names = {1: family, 16: family, 2: style, 17: style, 4: f"{family} {style}", 3: ps, 6: ps}
    for rec in font["name"].names:
        if rec.nameID in names:
            rec.string = names[rec.nameID]
    font.save(dst)


if __name__ == "__main__":
    main(*sys.argv[1:5])
