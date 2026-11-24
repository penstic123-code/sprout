// 装饰注册表：主题里 [skin.<名>] decor = ["..."] 用这里的名字。
// 皮肤本身（形状、尺寸、颜色、内容槽顺序、三级缩放）全是主题数据，不在代码里。
// 加一种新装饰 = 在这个文件夹新建一个文件 + 下面注册一行。
//
// 装饰可以提供这些钩子（都可选；坐标是相对元素中心的屏幕像素，b 见 node.js）：
//   rect(r, b, s)        改主体矩形（给标签页、尾巴、背卡让位置）
//   top(c, b) / bottom   沿上边（左→右）/ 下边（右→左）走时往轮廓里插几何（标签页、缺口、尾巴）
//   under(p, b, s, c)    主体底色之前画（背卡）
//   inside(p, b, s, c)   底色之后、边框之前画（色带、照片窗、横线）
//   over(p, b, s, c)     边框之后画（胶带、丝带、大引号）
//   area(a, b, s)        改内容区
//   claims(b)            自己画掉的内容槽，排版时跳过
import backs from './backs.js';
import band from './band.js';
import frame from './frame.js';
import gutter from './gutter.js';
import perforation from './perforation.js';
import quoteMark from './quote-mark.js';
import ribbon from './ribbon.js';
import ring from './ring.js';
import rules from './rules.js';
import tab from './tab.js';
import tail from './tail.js';
import tape from './tape.js';

export const DECOR = { backs, band, frame, gutter, perforation, 'quote-mark': quoteMark, ribbon, ring, rules, tab, tail, tape };

// 每种皮肤都带的装饰（样式里不设就看不见）。
export const ALWAYS = [tape];
