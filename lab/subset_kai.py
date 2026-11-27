# 从 lxgw/LxgwWenKai v1.530 官方 release 子集化 Regular / Medium，只留 lab 页面用到的字。
# OFL 有保留字体名（霞鹜…），子集算修改版，所以改名为 "Lab Kai"（和仓库里 pb-hand 改名 PB Hand 同理）。
import glob, os
from fontTools import subset
from fontTools.ttLib import TTFont

D = r'C:\Users\彭诗迪\AppData\Local\Temp\claude\4028238b9d6e3784\8768f9c4-7329-4f99-b1ac-f3ab9a2c36be\scratchpad\dl'
LAB = os.path.dirname(os.path.abspath(__file__))   # 脚本所在的 lab/：在 worktree 里跑，字体也写回那棵树
text = ''
for f in ['v3.html', 'fonts-compare.html', 'material.html', 'card.html', 'ai-demo.html'] + [os.path.basename(x) for x in glob.glob(LAB + r'\v3-*.*')]:
    try:
        text += open(LAB + '\\' + f, encoding='utf-8').read()
    except FileNotFoundError:
        pass
chars = set(c for c in text if ord(c) > 0x2E7F) | set(chr(c) for c in range(0x20, 0x7F)) | set('，。、：；！？「」《》（）·—…“”‘’')
for w in ('Regular', 'Medium'):
    font = TTFont(f'{D}\\LXGWWenKai-{w}.ttf')
    opt = subset.Options(); opt.layout_features = ['*']
    s = subset.Subsetter(opt); s.populate(text=''.join(chars)); s.subset(font)
    name = font['name']
    for rec in list(name.names):
        if rec.nameID in (1, 3, 4, 6, 16, 17):
            name.removeNames(nameID=rec.nameID)
    name.setName('Lab Kai', 1, 3, 1, 0x409); name.setName('Lab Kai', 16, 3, 1, 0x409)
    name.setName(w, 17, 3, 1, 0x409); name.setName(f'Lab Kai {w}', 4, 3, 1, 0x409)
    name.setName(f'LabKai-{w}', 6, 3, 1, 0x409); name.setName(f'LabKai-{w}-subset', 3, 3, 1, 0x409)
    font.save(f'{LAB}\\fonts\\LabKai-{w}.ttf')
    print(w, len(chars))
