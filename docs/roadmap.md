# 路线图和状态（唯一的施工入口）

每个阶段拆成几个包，一个包一个代理，包与包之间只通过 [architecture.md](architecture.md) 第 2 节的 crate 边界打交道。P1–P4 是最小可用闭环。
设计细节在 [design/](design/)，这里只写做什么、做到哪；包状态：未开始 / 进行中 / 已合（带提交号）。

| 阶段 | 状态 |
|---|---|
| P0 实验 | 已合 ba786ce |
| P1 骨架和画布 | 已合 ba786ce |
| P2 存储和命令 | 已合 ba786ce、184549a、65f9a7b |
| P3 画布上动手 | 包 ①②③④ 已合（fdffe52、447aefa），待负责人在真窗口里试 |
| P3b 地图层级和地名 | 已合 c203c42，已被 P10 ③ 的嵌套空间取代（`map.rs` 已删） |
| P4 聊天和模型 | 已合 1735ec5、1cc747b、2d6d401（合并 71d70df），待负责人确认 |
| P5 历史回放、进度、手绘 | 包 ① 已合 b73223d，包 ②③ 已合 960f366，待负责人看进度卡和笔迹的样子 |
| P6 关系白板 | 包 ①③④⑤⑥ 已合 cacd81a，包 ② 已合 e54f6b6 |
| P6b 检索 | 后端已合 e7a652f、cf6a65f、859ea73，稳健性 c9b3ad4 |
| P7 草稿、每日整理、MCP | 包 ① 已合 cacd81a，包 ② 已合 d0daaed、33a5689，包 ③ 已合 c7700a5 |
| P7b 自动整理 | 包 ① 已合 e24806d，包 ②③④ 已合 062db16（合并 6afd6d8） |
| P8 打磨和打包 | 包 ① 进行中：卡顿门槛 `scripts/perf-gate.ps1` 还没过 |
| P9 借鉴 MarginNote | 包 ① 聊天栏部分已合 758b96c（白板卡片里的链接待做），其余未开始 |
| P10 嵌套空间和枢纽 | 全部已合（main e9bab3b）；perf-gate 等空闲机器跑，负责人确认收起样子和动画手感 |
| P11 侧边导航和编辑页 | ① 网页样张已合，待负责人看样 |
| 视觉语言改版 | 已合（规则见 [design/visual-language.md](design/visual-language.md)）；旧皮肤和 chalk / kraft / riso 风格退役留档（`assets/theme/retired/`）。"线描手账"已被负责人 2026-11-25 否掉，现行方向是纸面编辑风格（见 visual-language.md） |
| P11b 目录 + 卡片流页 | 已合（c92da68） |
| P12 闪卡页 | 后端已合（b3ff35c，design/recall.md）：FSRS-5 排期、`review` / `review_queue`（分数只认用户本人）、复习记录存 SQLite 并写回进度；闪卡页界面和复习时的 AI 提示未开始 |
| P13 主页看板 | 未开始 |
| P14 日常管理 | 数据层已合（2eaa570，design/properties.md）：待办 = 带 `due` 的卡，`set_property` 勾掉，"今天" = `query { view: "today" }`；"今天"页面和主页待办界面未开始 |
| P15 表格组件 | 已合（618cb3b，VW7） |
| P16 数据库视图 | 查询层已合（2eaa570）：`query` 筛选、排序、分组、枢纽成员；视图页面和视图怎么存未开始 |
| 全库审查修复 | 审查已做（[review/2026-11-25-topdown.md](review/2026-11-25-topdown.md)），20 个修复包未开工，见「下一步」第 3 条 |
| PD 纸桌面（3D 纸卡原型搬进程序，取代平面白板样子） | 已排包，未开工：见「PD 纸桌面」和 [design/paper-desk.md](design/paper-desk.md) |
| 其余 | 未开始 |

## 下一步（2026-11-25 交接）

1. 视觉统一（负责人 2026-11-25：要质感，不要光滑低幼的卡通感；全应用用同一套视觉语言）：
   - 已合：
     - 聊天栏和控件（`shots/chrome2/`、`shots/chrome3/`）；
     - 卡片和纸（`shots/paper2/`）；
     - 卡片上的真实位图（`shots/image/`）；
     - 远近统一：所有纸都从 `kb-scene/src/sheet.rs` 画，标签级就是同一张纸，远看是写着淡墨条的纸，连线只用墨色（`shots/far/`）。
     - 规范在 `design/visual-language.md`。
   - 还没做：聊天里嵌入的白板预览在截图里是空的，正在 `shotfix` 里修。
2. P10 嵌套空间已全部合入（e9bab3b）。剩在空闲机器上跑 `scripts/perf-gate.ps1`，以及负责人看收起样子和动画手感。
3. P10 合完后先做一次全库自上而下审查，再开 P11。
   - 按 crate 分组，多个审查者并行，只读。
   - 查 bug、是否系统化（重复入口、散落的规则、同一件事两套实现）、耦合和依赖方向、死代码、过度设计、逐帧开销、字面量。
   - 每条发现都要核实。机械能判的规则写进 `scripts/`，不写成文字提醒。
   - 已做：结论在 [review/2026-11-25-topdown.md](review/2026-11-25-topdown.md)，修复包在下面「全库审查修复包」。
   - 修完跑一次全套测试，并在空闲的机器上跑 `scripts/perf-gate.ps1`。
### 全库审查修复包

发现、核实结果和欠账见 [review/2026-11-25-topdown.md](review/2026-11-25-topdown.md)。下文"#数字"指那份文档第一节的行号。

- 所有包的共同点：行号读自 e9bab3b，开工先对照当时的主线核一遍，对不上就停下交回。每包在自己的工作树里做（`C:\rust\wt\<包名>`），用自己的 `CARGO_TARGET_DIR`，交分支给协调者合。规矩同 anti-mess-workflow 固定段落。交回同 anti-mess-workflow 第 4 节的交回清单。写代码的包不改共享文档，文档句子写在交回里，由包 9 或协调者统一改。
- 状态（2026-11-25 晚）：
  - 第一批 1、3、4、5、6、7、8、9、10 已合（到 4a0bf0c），全套测试通过，`scripts/check.ps1` 全绿。
  - `shotfix` 已合（b04fd22）：整窗截图（`shots/full/`），每帧步骤由 `kb-app/src/frame.rs` 统一提供，窗口和截图共用。
  - 2026-11-25 晚又合入：fix2（包 2，ed3e1f4）、grain（纸纹放大上限）、stack（目录卡、钢笔合并线、远看真微缩，d0e22eb）、bend（手动弯线，5ad72c3）、palette（纸色和皮肤，53381b6）、最小化不再重置白板（6a84a58）、oneline（框间只画一条线）。没有在做的分支。
  - 遗留的小事，并进下一个相关的包：
    - ~~两个框中有一个展开时，框间的直接关系仍并进合并线（space.rs `connect` 不知道展开状态），递归展开包里一起理。~~ RX2（d773b50）已解决。
    - ~~线从别的纸叠后面穿过（例如 读书→生活 穿过 项目），递归展开或连线包里考虑绕开。~~ RX2 已解决。
    - batch.rs 的 merge 没有 Component、Stroke 分支：同一个 batch 改同一个组件或同一笔两次会走到 `unreachable!`。
    - 调色盘的皮肤小样偏小偏淡，换定稿视觉时一起调。
  - `perf` 已交回（82b10c1，只加了 bench 的 GPU 列，还没合）。结论：
    - 满载时量的数不能用，要在空闲机器上重跑 `scripts/perf-gate.ps1`。
    - 疑点：窗口和截图都选了 780M 核显，没选 RTX 5060 独显（`kb-render/src/device.rs`、`kb-app/src/surface.rs`）。空闲时用 `WGPU_POWER_PREF=high` 和 `low` 各量一次再定。
    - "写作"放大不展开，不是 `least` 的问题。原因是只有两层能展开，第二层的框一律收起。
  - 合完上面这些再开的包：
    - **性能（排第一，机器空闲时做）**：
      - 已做（babba6d）：①草稿纸叠虚线纸边每段一条折线（主因）改成一条路径；②纸叠字行宽度上限每帧抖动、排版缓存不中，已修；bench 原来不认 WGPU_POWER_PREF，已修；核显界面线程比独显快，默认保持核显；改后 1280 P99 4.0 / 最大 4.9，1920 P99 5.0 / 最大 6.0，门槛过。程序里没有键盘 - / + 缩放，并进整体打磨。
      - 主人 2026-11-25 反馈：点窗口的"-"最小化，再点开，很卡、会顿。
        - 已查到一个根因：window.rs:255-257 最小化时 `Resized` 是 0x0，surface 跳过了，但 `view.size` 照样设成 0。白板按 0 大小的视口裁剪，展开、层级、动画全被清掉；还原时一下子全部重算，展开动画重放。
        - 已修：尺寸为 0 时不改视口和 surface，最小化时不画，还原后接着原样画（window.rs `Resized`、`RedrawRequested` 两处守卫）。
        - 第二个根因（restore）：还原时系统再发一次原尺寸，`Surface::resize` 照样重建交换链；改成尺寸没变不重建。核显上真改大小时偶尔仍卡 2 秒。
      - 也要量键盘"-"缩小到全景再放大回来。
      - 先在 bench 里加这个场景：键盘缩小到全景，再放大回来。跑 perf-gate，并用 `WGPU_POWER_PREF=high` / `low` 各跑一次，比较核显和独显。
      - 疑点：
        - 选了核显；
        - 远看真微缩的字形变多（stack 包把门槛降到 `[lod] tiny`）；
        - 远看每张纸两层模糊影；
        - 换级时的样式合并和排版。
      - 量完修根因，门槛按 no-stutter（看最大帧和 P99）。
    - **递归展开**（主人 2026-11-25 看 Heptabase 后定）：框在屏幕上够大就摊开，一层层往里递归。远看是区域、标题、微缩卡。只有框在屏幕上很小时才收成目录卡。要改 board.rs 第一、二层的两段，改 space.rs 的 `Shown`（每个展开的框带自己的换算），笔迹、组件、连线跟着改，门槛放进主题 `[frame]`。最差情况要先量，慢就让小卡走便宜的纸形，远看去掉两层模糊影。
    - **整体视觉换成定稿**（主人 2026-11-25 定）：样张 `design/refs/directions/chosen.html`（= a13），数值都在文件顶部 `:root`。
      - 纸几乎纯白（`#FFFEFB`），桌面也很白（`#F8F7F4`）；厚度只往正下方露一点（a8 的做法），四周有柔影，贴着纸。
      - 纸纹用软件里同一张真实扫描图（`assets/texture/paper-fiber.png`），很淡。不用程序生成的噪点，墨线也不加滤镜毛边，手绘感由笔刷本身给。
      - 手写标题 + 宋体正文，一种纸、一种桌面、一种墨：纸色、样式、构图可以不同，材质和画风必须一样。
      - 以前的 A2 说明留作参考：
      - 卡片：厚卡纸、纸边、贴纸的影子、实墨、每张卡只有一处红、每种卡各有构图、去掉底部标签行。
      - 桌面：主人要"不要太暗太闷"，比 A2 的 `#D8D1C2` 浅，靠纸边和影子把纸托出来。
      - B（朱墨版面）存档在 `design/refs/directions/b-zhumo.html`，以后可以借用。
      - 主人看 A2 后又提了三条：
        - 卡片四周都要有立体感，像真卡片放在桌上：四周有环境影，侧边也有纸边，一角微微翘起。正在出 A3 样张。
        - 标题回到 A 第一版的手写体。
        - 字体要能自己设置：设置里能选标题字体和正文字体。字体本来就是主题数据（`$font_title`、`$font_serif`），要做的是设置页加选择，加上字体文件的加载。
    - **记录页 + 收集盒**（主人 2026-11-25 提的，要先出设计）：
      - 一个页面专门快速记录，写完进收集盒。
      - 盒子按分类和时间看。
      - 能把盒子里的卡拖到画布上。
      - 和"只记录、AI 每天整理"的原则（P7 草稿、每日整理）以及 P11 侧边栏一起设计。
  - 2026-11-25 夜 新协调者接手：已合 perf（bench 的 GPU 列，1344818）、包 12（d6fe7b5）、包 11（5efa5e7）、包 13（3838cfb；stage 是 begin + draw 两步，不是一个 step，因为工具条和拖动预览要用相机飞完这一帧的位置）、bmerge（99ef19b）。设计全部写完并合入：canvas-objects、reading、inbox、views、tokens、sync、recursive-expand、restyle-build、editor（重写）；系统图 system-map.md、归属图 ownership.md（检查 R13、R14）。又合：包 14（6fe5f26）、包 15（9f21879，三套风格收进 assets/theme/retired/styles/）、包 16（41bd89c；区域判断收成 `Snapshot::region_at`，往上走都经 kb-layout `chain`，B-S19 由 nest.rs `size_of` 只量改动前的子树）、设计交叉审查和施工总排期。又合：包 17（aa39a4d）、包 18（cba55ed）、包 19（162324f）、T1+T2（7d3148e）、restyle R1–R5、R7（到 f8b1a38）。审查修复包只剩 20（截图入口合一）。又合：批审小修（dd5bea2）、性能包（babba6d）；全套测试通过。正在做：RX1、CO1、T4。又合：T4（170a6ad）、CO1（db327f1）、T5（12c0d5a）、CO2（fed7368 + a3e0738）、RX1（549339d）、T3（2fac84c）；全套测试通过。又合：textfix（535f19f；parley 开 complex-scripts）。又合：RX2（d773b50；lift.rs 按代表画线，route::detour 绕开）。又合：elbow（a27669c；关系线、合并线改直角线，kb-scene channel.rs 后台稀疏网格 A* 绕开同空间的纸，同一空隙并排；route::detour 删；遗留：换了代表的线在框里那一小段不绕，并排先后只看一端）。又合：stack2（e95ae75；三档：目录卡 < `[frame] peek` ≤ 真微缩 < `[frame] open` ≤ 摊开，微缩算进 budget；封面照取框里第一张图；`far_image` 皮肤在远看纸形上也留图；perf 待量）。又合：CO3（e1ac37f；wave 皮肤、player.rs 播放线程、media_probe.rs 后台波形；拖入改在命令线程量尺寸，每种文件都有尺寸）、fixb（ebfbca1）。又合：E8（fe77360；`pencil::sample` 画样条，删 `[brush.*] icon`，`[draw] colors` 本来就是色板名；顺修工具条 dpr 双重缩放）。又合：E1（2eea787；侧边栏，页面表 kb-app page.rs `rows()`，会话 / 搜索 / 设置暂时打开聊天栏、搜索框、设置面板，E6 / E7 改成 `Opens::Page`）、键盘缩放（ae23f1d）、批审修 null 参数（aa4bbfc）。又合：包 20（cac122b；`kb-app <库> --shots <组> <目录>`，组 board / space / line / ink / chat，组名错列出全部；删 p7b2 等过时场景；co2 加 tiny 级）。审查修复包 1–20 全部完成。perf-gate（a94ec9e 之后）：1280 P99 6.1 / 最大 7.4，1920 P99 5.2 / 最大 6.4，过。RX2 的 perf-gate 等低负载时随批量。--rx2-shots 截图程序在协调者 scratchpad，包 20 合后登记。欠账：远看 tiny 纸形无纸跳过还没截图验证（截图缺更远一档，包 20 加）。
  - 主人 2026-11-25：少审查，一批合起来审一次，测试每批跑一次。
- 批次和合入顺序：同一批的包文件不重叠，可以并行。下一批要等上一批全部合入。
  - 第一批：1、2、3、4、5、6、7、8、9、10。2 和 3 都在 kb-command，但文件不重叠，先合 3 再合 2。
  - 第二批：12、13。
  - 第三批：11、14（要等协调者定 Markdown 的做法）、15（要等主人定风格去留）、16。
  - 第四批：17、19。
  - 第五批：18。
  - 第六批：20。
  - 每批合完跑一次检查脚本，修完全部再跑一次全套测试和 perf-gate。

**包 1 存储写入安全**（Opus）
- 目标：写文件失败不再让内存和库分叉；CRLF、BOM、复制的笔记、撤销收编留下的原文都不丢不重（#1–#4）。
- 先核现状：下面的行号和行为。
- 已查明事实：
  - `kb-store/src/core.rs:227-241` 先 `log` 再 `finish`，finish 失败时 `self.rev` 已经前进；重启在 `:89-91` 重放 pending。
  - `md.rs:53-56` 的 `split` 只认 `"---\n"`。
  - `filename.rs:20-28` 的 `claim` 对每篇都生效；`core/write.rs:45-56` 解析失败就覆盖；调用在 `core.rs:306`。
  - `core.rs:157` 按文件名排序、`:185-189` 先到先得、`:306-311` 写完删旧路径；`core/external.rs:60` 跳过同 id 的副本。
  - 落库分散在四个 `put` 里，各带 `_ =>`（`sql_state.rs:18` 等）。
  - `core.rs:298、308` 用 `let _ = fs::remove_file`；`:180` 用 `fs::write`。
  - `op_log.rs:26-28` 的 inverse 列没人读。
- 做法：
  - `apply_until` 在 `log` 之前先完成已有的 pending，还失败就拒绝新操作；finish 失败后 `rebuild()`，让快照和库对齐。
  - `split` 去掉 BOM，认 `\r\n`。
  - declined 表多存一列 id，claim 只对同 id 生效。
  - 第二个文件出现同一个 id 时换一个新 id，作为 external 操作进日志；rebuild 用 `node_index.path` 定谁是正本。
  - 收成一个穷举的 `persist`，不写 `_`。
  - 删文件失败返回错误。
  - Change 两边都为空就拒收（A-S11）。
  - inverse 列写空串。
  - 删 `suggested_` 迁移（`md_relation.rs:7-8、41-44、56-59`，`core.rs:177-184`）。
- 文件范围：`crates/kb-store/src/**`；`kb-store/tests/roundtrip.rs` 和样例（加 CRLF、BOM、复制笔记各一份）。
- 不做什么：快照改 `Arc<Node>`；scan 增量（包 11）；外部删除的重挂父级（欠账）。

**包 2 命令权限与组合**（Opus）
- 目标：命令"能不能进 batch、跳不跳 follow、只归用户"由 `Command` 上的一个标记决定。禁用名单下放到命令层，batch 每一步都查（#7、#9、#10、#11）。顺带修：取消一轮后，改动照样进撤销历史（#15）。
- 先核现状：三份名单和取消路径。
- 已查明事实：
  - `kb-command/src/commands/batch.rs:84` 只挡 undo、redo、batch、review。
  - `lib.rs:137` 按名字跳过 follow；`accept.rs:46` 是另一份名单；`review.rs:42-45` 自己查 actor。
  - `accept.rs:19-26` 读存储；`batch.rs:40-66` 只留首尾。
  - kb-ai `session.rs:278` 只查顶层，`:291-298` 只查 hold；取消在 `:51-55、:115-121`，`Action(done_ops)` 在 `:157-167`。
  - kb-app `chat/mod.rs:112、:171、:207` 丢掉 TurnHandle。
  - kb-mcp `server.rs:24` 的 EXCLUDE 写在代码里。
  - `ai-defaults.toml:46-50` 漏了 decline。
  - `lib.rs:56` 的 `Ctx.op_id` 没人设。
- 做法：
  - `Command` 加 `fn traits(&self) -> Traits { raw, reads_store, user_only }`，默认全 false。
  - undo、redo、settle 标 raw；accept、decline、chat_*、review 标 reads_store。user_only 按协调者定的权限表（推荐 accept、decline、review、confirm_relation、reject_relation、undo、redo）。
  - batch 拒收 raw 和 reads_store。
  - `Ctx` 加 `deny`：kb-ai 填 tools_exclude，kb-mcp 填它的名单；`Engine::plan` 和 batch 每一步都查 deny 和 user_only。
  - 删掉 session.rs 的 hold 特判、review 的 actor 特判、三份名字名单。
  - 取消不再抢发 Done：后台按 Action → Done 的顺序发；界面换会话时把接收端留到收到 Done 为止。
  - 删 `Ctx.op_id`；`tool_specs` 直接返回 Vec。
- 文件范围：`kb-command/src/{lib.rs, tool_schema.rs}`、`commands/{mod.rs, batch.rs, accept.rs, decline.rs, review.rs, undo.rs, redo.rs, settle.rs, chat_*.rs, confirm_relation.rs, reject_relation.rs}`；`kb-ai/src/session.rs`；`kb-mcp/src/server.rs`；`assets/prompts/ai-defaults.toml`；`kb-app/src/chat/{mod.rs, model.rs}`。
- 不碰：包 3 的文件（nest.rs、connect.rs、suggest.rs、propose_topic.rs、notes.rs）。
- 不做什么：命令改名、输出键统一（欠账）。

**包 3 命令层规则小修**（Sonnet）
- 目标：不再写出包含环、语义自环，包含边不再带存不下的说明（#5、#8）。
- 已查明事实：
  - `kb-command/src/nest.rs:115-120` 用 `reaches(self.snap…)`。
  - `propose_topic.rs:89-97` 新建分支不查环，`:73-87` 改已有主题时不调 `detach`，`:94` 没过 `tidy`，`:61` 的枢纽分支不查 `retired()`。
  - `connect.rs:67-77` 的 child 可以带 note，`connect.rs:31` 的 `reaches` 每访问一个节点扫一遍全部关系。
  - `suggest.rs` 不查 `from == to`。
- 做法：
  - 第 1 条的成环检查改用"快照 + 本次改动"（`notes::makes_cycle(self.snap, &self.changes, f)`）。
  - connect 收到 child 带 note 时报错（A-M5 方案 ①）。
  - connect 和 suggest 拒绝自环。
  - propose_topic 三个分支都 `detach`，新建分支套 `tidy`，枢纽分支查 `retired()`。
  - `reaches` 先建一次包含邻接表，`seen` 用 HashSet。
- 文件范围：`kb-command/src/{nest.rs, notes.rs}`、`commands/{connect.rs, suggest.rs, propose_topic.rs}`。
- 不碰：包 2 的文件。
- 不做什么：nest 的几何（包 16）。

**包 4 主题和渲染：崩溃与卡顿**（Sonnet）
- 目标：token 成环时报错，不再崩溃（#25）；纸纹贴图不再一帧没用就丢（#24）；渲染和主题的逐帧小分配去掉。
- 已查明事实：
  - `kb-theme/src/load.rs:86-91` 的 `resolve` 无深度地递归。
  - `kb-render/src/tiles.rs:33-35、:87-93、:150-158` 一帧没用就 sweep 掉 Paper 贴图，回来时重做 1 MB RGBA。
  - 样式驻留查表、量字缓存的 String 分配、小图每档重解码、`keep_atlas` 见 E-S1、E-S3、E-S5、E-S6。
- 做法：
  - `resolve` 带一个访问栈，遇到环报"token 成环：a → b → a"。
  - Paper 贴图常驻，不进 sweep。
  - 量字缓存的键改成借用（或预先哈希），并给一个条数上限，上限写进主题设置。
- 文件范围：`crates/kb-theme/src/**`、`crates/kb-render/src/**`。
- 不做什么：删 token 和风格（包 15）。

**包 5 检索、枢纽、排布算法**（Opus）
- 目标：正文按段切块（#12）；旧枢纽按层认领（#13）；push_apart 不推自己（#14）。
- 已查明事实：
  - `kb-retrieval/src/blocks.rs:18-20` 的分隔符是 CRLF 字面量，`sync.rs:69-71` 的测试本该失败。kb-retrieval 里还有 5 个 CRLF 文件：download、lib、settings、tokens、worker。
  - `kb-graph/src/pivots.rs:88` 的 reserved 不含种子自己；`:110-124` 用正在更新的 `used` 判断"下属没认领"。
  - `kb-layout/src/place.rs:52-77` 遍历时包含被推的自己。
- 做法：
  - 用 `"\n\n"`，先把 `\r\n` 换成 `\n`，6 个文件转 LF。
  - 认领判断改用上一层结束时的 `used` 快照，reserved 收进种子自己。
  - `pending` 存 `(Option<Id>, Rect)`，跳过同 id。
  - 分层收不动就停（C-S1）。
  - hybrid 先滤后截（C-S10）；flat 只部分排序前 k（C-S11）。
- 文件范围：`crates/kb-retrieval/src/**`、`crates/kb-graph/src/pivots.rs`、`crates/kb-layout/src/place.rs`。
- 不做什么：整理比对阈值（C-S2–S6，欠账）；`organize_agenda.rs`。

**包 6 白板场景：退出聚焦和卡顿**（Opus）
- 目标：退出聚焦或树状图时成员滑回（#17）；折行、连线、笔迹缓存不再逐帧做和数据量成正比的活（#18–#20）。
- 已查明事实：
  - `kb-scene/src/board.rs:318-324` 退出那一帧 `pulled` 被重算成空；`:389-397` 只遍历 `pulled.items`。
  - `measure.rs:66-104` 每个词 `concat`、`format!`，整行反复重算宽度（主循环 `:73-89`，省略号 `:97-99`）。
  - `board.rs:626-663` 每帧扫全部 lines、links。
  - `ink/mod.rs:40-53` 在键变化时全量重建；键在 `space.rs:293、:326-332`，含展开进度。
  - 死代码：`node.rs:52-56` 的 `reach()`、`basis.rs:411` 的 `Basis.key`、`noise.rs:241` 的 `unit()`、`board.rs:96` 的 `pulled: Arc`、`Board::new` 的 zoom 参数。
- 做法：
  - 退出过渡期间保留上一份 `pulled`，直到动画结束。
  - wrap 逐词累加宽度、不分配，超过 max_lines 立即停。
  - 连线按"每个子项的连线下标"只取可见的那些（space-build.md 两层裁剪写的就是这个）。
  - 笔迹键去掉展开进度，展开时只做变换。
  - 组件、样式缓存不逐帧重建（D-Z4、D-Z5）。
  - 删上面的死代码。
- 文件范围：`kb-scene/src/{board.rs, measure.rs, space.rs, ink/*, node.rs, basis.rs, noise.rs, components 相关文件}`。
- 不做什么：`space.rs:157-166` 的 up/down（包 16）；`Board.space`（包 18）。

**包 7 kb-app：编辑保存和后台结果**（Sonnet）
- 目标：保存卡片不覆盖别人的改动（#26）；编辑不被别的卡打断丢字；预览、Keyed 不再卡住或空转（#27、#28）；取景框换算局部坐标（#29）。
- 已查明事实：
  - `kb-app/src/window.rs:609-616` 拿最新快照判断改没改，`edit.rs:10-22` 没记开始编辑时的值。
  - `window.rs:220-226` 的 `Created` 直接 `start_edit`；`:786-788` 卡片移出视野后 editing 还在。
  - `chat/preview.rs:60-64、:121-123` 只在 art() 里收结果；`window.rs:803` 看到 busy 就继续重画。
  - `background.rs:81-91` 的 `take` 先清 waiting。
  - `chat/preview.rs:153-157`、`focus.rs:6-14、:31`、`camera.rs:120` 只按 region 过滤；`preview.rs:179` 用 `default_space()`。
- 做法：
  - Edit 记下开始编辑时的标题和正文，只发真正改了的字段。
  - `start_edit` 之前先 `finish_edit()`；换空间时 `finish_edit()`。
  - 预览在每帧开头收后台结果，不依赖 art 被调。
  - `take` 只在 key 匹配时清 waiting。
  - 外接框按 `instance.parent` 换算到当前空间（用 kb-layout 已有的 `convert`）。
  - 预览用窗口传进来的 `[space]`。
- 文件范围：`kb-app/src/{window.rs（只动上面列出的函数）, edit.rs, chat/preview.rs, background.rs, focus.rs, camera.rs（只动 fit）}`。
- 不碰：`chat/mod.rs`、`chat/model.rs`（包 2）。
- 不做什么：拆 window.rs（包 13）；region_here（包 13）。

**包 8 脚本规则**（Sonnet）
- 目标：审查结论第六节的 12 条规则写进 `scripts/`，有一个总入口。
- 已查明事实：
  - `scripts/check-deps.ps1:51` 规则四是单行正则，`:68` 规则八按文件名豁免，`:29-30` 是重依赖表，`$allowed` 里没有 kb-cli，`:1` 还指向 plan.md 2.2。
  - `kb-render/src/tiles.rs:8-11` 分组导入了 `noise::hash32`。
  - 全库有 24 个 `i/crlf` 文件。
- 做法：
  - 新建 `scripts/check.ps1` 串起全部检查。
  - 每条规则在文档串里写"查什么、防什么"。
  - "修完转红"的规则先按黄跑，交回里写清各在哪个包合入后转红。
  - CRLF 和字面量用基线文件，基线只减不增。
  - 规则四被 tiles.rs 破的那一处，交回里报给协调者（由包 4 修，或者把 hash 挪到叶子位置），这个包不改 kb-render。
- 文件范围：`scripts/**`；`CLAUDE.md`「Before a commit」一句（改成跑 check.ps1）。
- 不做什么：改任何 crate 的代码。

**包 9 文档对齐**（Sonnet）
- 目标：#36 列的文档和代码对不上的地方，以代码为准改掉。design 和 architecture 里不再有 `文件.rs:行号`。
- 已查明事实：
  - architecture.md:50 写 kb-command 发布快照，实际是 kb-store `feed.rs`。
  - :46、:82 写 kb-domain 只依赖 serde，实际还有 aho-corasick。
  - :101 的"按区域分块"和代码不符。
  - :127 写"只留四类测试"，实际有 26 个测试文件。
  - :17、:19 列了 pulldown-cmark、petgraph，没人用。
  - data.md:73 写笔迹用世界坐标。
  - editor.md:20 引用的 `ink.rs` 已变成目录。
  - space.md 有两处还写着"线描手账"。
  - commands.md 4.1 的命令清单和 Change 列表过时：改成指向 `kb <库>` 的帮助。
  - space-build.md 的行号引用失效。
  - D 第五节、E-D1–D8、F-D1–D8 列了更多。
  - 代码注释里的过时句（`instance.rs:15` 的"世界坐标"等）交给碰到那个文件的包。
- 文件范围：`docs/architecture.md`、`docs/design/*.md`（含 data.md）、`docs/README.md`（G-M15 的三处）。
- 不碰：roadmap.md、decisions.md、review/。
- 不做什么：改代码注释。

**包 10 死代码（命令和测试）**（Sonnet）
- 目标：删掉确定没用的东西。
- 已查明事实：
  - `kb-domain/src/relation.rs:18` 的 `SpatialParent` 没有构造者；`kb-ai/src/pivot_map.rs:33`、`kb-cli/src/pivots.rs:71` 只过滤它；`kb-app/src/spotlight.rs:23` 有一个永远筛不出东西的菜单项。
  - `kb-cli/src/synth.rs:185` 用 `engine.store().apply` 绕过命令层。
  - `kb-ai/src/organize.rs:101-103` 没材料时也往整理会话写一条。
  - `kb-ai/src/providers/claude_tests.rs` 四个测试真 sleep，合计约 50 秒。
- 做法：
  - 删 SpatialParent 和那个菜单项。
  - synth 挪进 `kb-cli/examples/`（造测试数据用，不该是用户命令）。
  - 没材料时只记运行日期。
  - 测试删哪些按协调者的决定。
- 文件范围：上面列出的文件，加上 `kb-cli/src/main.rs` 的注册。
- 不做什么：主题和控件的死代码（包 15）。

**包 11 存储增量与慢路径**（Sonnet，依赖 1、12）
- 目标：写一篇不再全库重读、不再全库重解析；派生表版本一变时不再丢向量。
- 已查明事实：
  - `kb-store/src/vault.rs:63-65` 丢掉了事件路径；`core/external.rs:35` 读全部 .md。
  - `core.rs:351-379` 的 relink 解析全部正文。
  - `schema.rs:13-15` 的 DROP_DERIVED 含 embedding。
  - `embedding.rs:25` 每批全表 DELETE。
- 做法：
  - `Job::Scan(paths)`，只在启动和 notify 溢出时全扫。
  - relink 按 `edge_index` 的 pending 和 reference 反查。
  - embedding 单独一个版本键。
  - 只在模型变了时删旧向量。
  - `names.rs:29-33` 的 hash 和 `core.rs:414-416` 的 stamp 改用包 12 的 `fnv64`，declined 表旧行清掉（演示库不回填）（A-S5）。
- 文件范围：`crates/kb-store/src/**`。
- 不做什么：快照结构。

**包 12 快照查询单一来源**（Sonnet）
- 目标："找实例、枢纽成员、可信关系、找白板、点在哪个区域、内容哈希"各只有一个函数（#33）。
- 已查明事实：
  - 成员读法见 #33。
  - 找白板有 6 份：`place.rs:42`、`update_progress.rs:68`、`update_relation_board.rs:82`、`draw.rs:208、:235`、`summary.rs:58`；kb-ai `session.rs:285` 是第 7 份。
  - 查实例有二分、线性、to_string 三种写法：`move_.rs:34、51`、`style.rs:31`、`draw.rs:220、231`、`nest.rs:355`。
  - 可信关系两份：`pivot_map.rs:31-38`、`kb-retrieval/src/hybrid.rs:71-77`。
  - 区域判断三份：`kb-app/src/window.rs:625-634`、`ops.rs:251-262`、`sketch.rs:125-139`。
  - FNV-1a 两份：`kb-domain/src/relation.rs:79`、`kb-retrieval/src/blocks.rs`；kb-store `names.rs:29-33` 用的是 DefaultHasher。
  - `summary.rs:12、:28` 是 O(n²)。
- 做法：
  - kb-domain 的 `Snapshot` 加 `instance(id)`、`members(id)`（confirmed、在用的）、`region_at(space, p)`。
  - `Relation` 加 `trusted(min)`。
  - 加 `fnv64`。
  - kb-command 加 `notes::region(snap, s)`。
  - 替换 kb-command、kb-ai、kb-graph、kb-retrieval、kb-cli、kb-scene basis.rs 里的调用。
- 文件范围：上面这些 crate 里涉及的文件。
- 不碰：kb-app、kb-store。kb-app 的三处由包 16 改，kb-store 的哈希由包 11 改。
- 不做什么：nest 的几何。

**包 13 window.rs 拆分和页面接口**（Opus，依赖 7）
- 目标结构：
  - `window.rs` 只留 winit 回调和事件路由。
  - `stage.rs`：Board、Camera、cull 的 Latest 和 shown，`step(snap, view, ui, now) -> Frame`，窗口、截图、bench 共用一份。
  - `layers.rs`：一个 `run_layer`，替换五段一样的 take、set_reduced、new、finish、放回。
  - `canvas.rs`：press、release、link、drop_target、create、编辑开始和结束、save_note。
  - `nav.rs`：jump、escape、fly_in、fly_out、focus_region、arrange。
  - `intents.rs`：各工具条、面包屑、聊天、线按钮、提议的意图分发。
  - `page.rs`：`Page` 接口（`frame`、`event`、`wants_board`）和一张页面表。白板是第一个页面，白板专属的状态收进 `board_page.rs`。
  - region_here 只在发消息时算，不再每帧算（#31）。
  - Board 只暴露 `drawn() -> Option<&Cull>`，用 `Spaces` 下标的函数只收 `&Cull`（G-M7）。
  - 去掉逐帧小分配（F-S10）。
- 已查明事实：
  - window.rs 867 行，App 21 个字段，Live 18 个字段。
  - 事件入口在 `:162-353`，输入路由 `:370-445`，命令和编辑 `:445-657`，镜头跳转 `:523-571`，每帧 redraw `:658-867`。
  - 五次 `Ui::new` 在 `:734-766`。
  - 同样的每帧步骤在 `camera_shots.rs:102-109`、`tree_shots.rs`、`bench.rs:99-122` 各抄了一份。
  - extending.md 没有"页面"一行。
- 文件范围：`kb-app/src/{window.rs, main.rs（只加 mod）, 新文件}`、`bench.rs`、`camera_shots.rs`、`tree_shots.rs`（只改成调 stage）。
- 不做什么：合成一个 Ui（包 17）；当前空间（包 18）；改行为。这个包是纯搬家加接口，行为必须不变。

**包 14 Markdown 块模型**（Opus，依赖 5、协调者定 Markdown 的做法）
- 目标：一个 Markdown 读法（块、行内、链接），检索切块、卡片内容、kb-ui 聊天 markdown、双链都调它。P11 编辑页直接用它。
- 已查明事实：
  - 四份手写：`kb-retrieval/src/blocks.rs`（36 行）、`kb-scene/src/content.rs`（103 行）、`kb-ui/src/markdown.rs`（130 行）、`kb-domain/src/link.rs`（62 行）。
  - 没有 Cargo.toml 引 pulldown-cmark，architecture.md 却列它为选定。
- 做法：按协调者的决定。推荐 kb-domain 新 `markdown.rs`，用 pulldown-cmark（无默认特性），输出块列表（段落、标题、列表、引用、代码、图片）和行内（强调、双链、链接）。check-deps 的 kb-domain 白名单加它。
- 文件范围：`kb-domain/src/{markdown.rs, lib.rs, link.rs}`、`kb-retrieval/src/blocks.rs`、`kb-scene/src/content.rs`、`kb-ui/src/markdown.rs`、根 `Cargo.toml`。
- 不做什么：编辑。

**包 15 主题和控件死代码**（Sonnet，依赖 4）
- 负责人 2026-11-25 定了三件事：
  - bauhaus、blueprint、ink 三个风格收进 `assets/theme/retired/`，只留默认的纸质风格；
  - 皮肤里暂时没用到的装饰（引号水印、计数线等）先留着；
  - 演示库升级时照旧整库重建。
- 包 10 留下的活一并做：清掉 `[edge.spatial_parent]` 死段，visual.md 的「四种关系」改成三种。
- 目标：删掉没人引用的 token、控件、字段、枚举值。按主人的决定处理三个内置风格：收进 `assets/theme/retired/styles/`，或者补齐 blueprint 缺的 token（#23）。
- 已查明事实：
  - 没人引用的 token：default.toml:22 的 `code_bg`，`font_note`、`r_s`、`r_card`、`r_l`、`r_pill`、`w_hair`、`w_bold`。
  - slider、switch、panel 只有 gallery 在用。
  - TapeStyle、`Global.misregister`、FillMode 的 Hatch/Dots/Grain、TextureKind 的 Lines、`Align::Center`、`NodeStyle.doodle`：E-C5–C11。
  - `kb-scene/src/skins/quote_mark.rs` 没人引用（G-C4）。
  - blueprint.toml:2-19 缺 ui_side、ui_bubble、card2、ink3、ink4、paper_edge、blue。
- 文件范围：`assets/theme/**`、`crates/kb-theme/src/**`、`kb-ui/src/widgets/{slider,switch,panel}.rs` 和 `lib.rs`、gallery、`kb-scene/src/{painter.rs, skins/*}`。
- 不碰：`kb-ui/src/widgets/chat_list.rs`（包 17）。
- 不做什么：P11 用的主题段（`[ui.sidebar]` 等）保留。

**包 16 几何只留一份**（Opus，依赖 3、6、12、13）
- 目标结构：
  - kb-layout 公开纯函数 `up(origin, pos, scale, p)` 和 `down`，以及 `Spaces::of(&Snapshot, &SpaceSettings)`、`ancestors(id)` 迭代器。
  - kb-scene 的 `Spaces` 改名 `SpaceView`，免得和 kb-layout 的同名；它的 up/down 改调 kb-layout。
  - kb-app 的 camera transform 用 `up` 组合，不再自写公式。
  - 运行时 6 处"从快照建 Item"都改用 `Spaces::of`；nest.rs:345 的子树建法保留。
  - 沿父级往上的循环都改用 `ancestors`。
  - 框里拖一下只算改动前那棵子树（B-S19）。
  - `size` 和 `size_or` 留一个。
  - kb-app 的三份区域判断（region_here、`ops.rs` 的 create、`sketch.rs` 的 region_at）改调包 12 的 `Snapshot::region_at`。
- 已查明事实：
  - 三份公式：`kb-layout/src/space.rs:72-80`、`kb-scene/src/space.rs:157-166`、`kb-app/src/camera.rs:253-263`。
  - 建 Item 的地方：`kb-scene/src/space.rs:100-101`、`kb-app/src/ops.rs:367`、`spotlight.rs:154`、`tree_view.rs:63`、`kb-command/src/nest.rs:479`（`:345` 是子树）；`ops.rs:437` 在测试里。
  - 祖先循环在 `kb-scene/src/board.rs:618、717`、`kb-app/src/ops.rs:351`、`window.rs:551`（包 13 后在 nav.rs）、`kb-command/src/commands/move_.rs:54`、`kb-scene/src/tree.rs`。
  - camera 的变换带动画中的 `pin`，不能直接换成只认快照位置的 `convert`。
- 文件范围：`kb-layout/src/space.rs`；`kb-scene/src/{space.rs, board.rs, tree.rs}` 及引用 `Spaces` 的文件；`kb-app/src/{camera.rs, ops.rs, spotlight.rs, tree_view.rs, nav.rs, canvas.rs, sketch.rs}`；`kb-command/src/{nest.rs, commands/move_.rs}`。
- 不碰：包 17 的文件。
- 不做什么：当前空间（包 18）。

**包 17 一帧一个 Ui 和统一命中表**（Opus，依赖 13、14、15）
- 目标结构：
  - 一帧只有一个 kb-ui `Ui`，各层按 z 序摆：聊天栏 > 工具条 > 面包屑 > 手绘条 > 线和提议按钮 > 白板。
  - kb-ui 自带一张命中表：每层登记自己的矩形，`top(p) -> Layer`，只有最上面那一层拿到 pointer 和点击。弹出层（菜单、链接预览）登记在最上面，关菜单那一帧照样挡住（#21）。
  - kb-app 的 `on_chat`、`free`、`covered`、五个 `over` 和 `:769` 的避让名单全部删掉（#30、#38）。
  - chat_list 的链接 Id 带消息序号（#22）；聊天列表不再逐帧哈希全文；控件样式不再逐帧合并（E-S2、E-S4）。
  - 删 chat_list 的图标分支（E-C5）。
- 已查明事实：
  - kb-app `window.rs:734/742/751/759/766` 五次 `Ui::new`，结果在 `:795-799` 拼合。
  - 名单在 `:252`（5 项）、`:692-694`（只排 pane、bar、edges）、`:769`。
  - `edge_bar.rs:15-21` 持有 ui 和 hits，`proposal_bar.rs:3、33` 共用它，并带 `covered` 补丁。
  - 五份 `over`：`board_bar.rs:71-74`、`edge_bar.rs:28-31`、`ink_bar.rs:46-49`、`crumbs.rs:26-29`、`chat/mod.rs:77-80`。
  - kb-ui 一侧：`ui.rs:116`、`widgets/menu.rs:29-31`、`link_preview.rs:28-31`、`chat_list.rs:262、:278`。
- 文件范围：`crates/kb-ui/src/**`；`kb-app/src/{layers.rs, intents.rs, board_bar.rs, edge_bar.rs, ink_bar.rs, crumbs.rs, proposal_bar.rs, chat/view.rs, chat/mod.rs（只删 over）, window.rs 路由}`。
- 不碰：包 16 的文件。
- 不做什么：egui 浮层（编辑框宿主，P11-5）。

**包 18 当前空间只有一个主人**（Opus，依赖 16、17）
- 目标结构：
  - `Camera.path` 是唯一来源。
  - `Board::frame` 收 `here` 参数，删掉 `Board.space` 和 `set_space`。
  - 删掉 `Bar.space`。Spotlight、TreeView、Search 提到 App（或白板页面）上，key 从 `here` 来，Bar 只负责画。
  - `Live.shown` 改用 `board.cull()`。
  - `settle` 并进 `Interact`。
- 已查明事实：
  - 字段和 `set_space` 在 `kb-scene/src/board.rs:190-197`。
  - 写者：`kb-app/src/camera.rs:69、96、126、171、184`、`window.rs:673`、`bench.rs:185、194`、`shots.rs:228`。
  - 读者混读：`window.rs:357、688` 读 `board.space()`，`:421、433、488、587、627` 读 `camera.here()`，`tree_shots.rs:53-94` 读 `board.space()`。
  - `board_bar.rs:31-36` 有 `Bar.space`，Search、Spotlight、TreeView 都挂在 Bar 上。
  - 包 13 之后，这些行的位置会变，以合入后的主线为准。
- 文件范围：`kb-scene/src/board.rs`；`kb-app/src/{camera.rs, stage.rs, board_bar.rs, board_page.rs, spotlight.rs, tree_view.rs, interact.rs, bench.rs, shots.rs, tree_shots.rs}`。
- 不做什么：几何。

**包 19 设置一个主人**（Sonnet，依赖 13、16）
- 目标：kb-app 只有一份设置，由命令线程持有，改了就发 `Reply::Settings(Arc<..>)`，界面和定时器只读这一份。整理定时器并进命令线程的 `recv_timeout`。kb-settings 的 `set` 改成原子写，只有 NotFound 才当没有文件（B-S23）。
- 已查明事实：
  - 六处各读磁盘：`kb-app/src/vault.rs:21`、`ai.rs:79、118`、`organize_timer.rs:43`、`chat/links.rs:37`、`chat/preview.rs:179`（`default_space()`）、`window.rs:77`。
  - `kb-settings/src/lib.rs:44` 用 `fs::write`，`:27` 是 `.ok()`。
- 文件范围：`kb-app/src/{vault.rs, ai.rs, organize_timer.rs, ops.rs, chat/links.rs, chat/preview.rs}`、`crates/kb-settings/src/lib.rs`。
- 不做什么：设置页界面（P11）。

**包 20 截图入口合一**（Sonnet，依赖 13、18）
- 目标：
  - 一个 `--shots <组> <目录>`，shots.rs 里一张表 `[(名, fn)]`，按功能大约五组：白板、空间、线、手绘、聊天。
  - 画帧统一走 stage。
  - 删已验收的阶段专用画面和 `--map-shots`；删 bench 的 `--inline` 和 `Spotlight::wait`。
  - 只给截图用的函数挪出 `demo.rs`。
  - 如果主人定了收起风格，"每种风格一张"的循环一并删掉。
- 已查明事实：
  - `kb-app/src/main.rs:110-155` 有 16 个入口，`:153` 还在分发 `--map-shots`；`*_shots.rs` 14 个文件，加上 shots.rs。
  - `bench.rs:8、168-170`；`demo.rs:91-99、206-211`。
- 文件范围：`kb-app/src/{main.rs, shots.rs, *_shots.rs, bench.rs, demo.rs, spotlight.rs（只删 wait）}`。
- 不做什么：演示库版本清空（等主人定）。

4. 然后 P11 编辑页、P11b 目录 + 卡片流、卡片样式自动认和"换样子"按钮，再往后 P12–P16。

## 施工总排期（2026-11-25 夜，协调者）

### 视觉重做 j（2026-11-26 排）

样张 j 定稿，施工方案和包表在 [design/restyle-v3.md](design/restyle-v3.md)（取代 restyle-build.md 的样子部分）。先后：V1 → V2 ∥ V3 → C → V4 → B1 → B2 ∥ B3 ∥ B4a → B4b → B4c；V0、P12a 随时；屏 S1–S10、P12b / c 按 restyle-v3.md 4.4。冲突待主人定的几条在 restyle-v3.md 第 5 节。

| 包 | 状态 |
|---|---|
| V1 令牌 | 已合（6e7915f；偏离记在 restyle-v3.md 1.9） |
| V0 文档同步（已定的冲突） | 已合（41cc054） |
| V3 字体 | 已合（15789a3）：PB Kai（霞鹜文楷 v1.530 Regular + Medium，GB2312 子集，约 7.4 MB），pb-hand 已删；中粗要等第一处 500 字重上屏再核 |
| V2 渲染 | 已合（83d0c1d）：成对影、棱、凹槽、满版照片、字距、干净图标线、`Prim::Layer`，字体一个来源（`kb_text::fonts::install`）；perf-gate 1280 P99 6.3 / 最大 9.6，1920 P99 3.9 / 最大 6.0。欠：不算门槛的"平铺一万张全景平移"1280 P50 12.7 / P99 15.0（无旧基线可比），B2 远看三档时一起查 |
| 第九批批审 | [review/2026-11-26-batch9.md](review/2026-11-26-batch9.md)；fix9i（c60d0a6）、fix9r（6cf1417，位图缓存上限改到 `[render] image_cache_mb`，`assets/render/defaults.toml`）已合；fix9e（c9f74a3：写回永不丢字，规则见 editor.md「写回对不上时」；页上正文一条量字路）、fix9x（ea449c3：格式表一处、哈希只在文档线程、`extract_file` 权威表、derived 10、`[import]`/`[export]` 默认值进 assets/import/defaults.toml）都已合。欠：附件块文字仍常驻检索线程内存 |
| 第九批收尾 | 全部测试 154 过 0 败；perf-gate 1280 P99 6.2 / 最大 7.4，1920 P99 5.0 / 最大 9.7，过（负载 21%）。不算门槛的平铺一万张全景平移 P50 约 15 / 最大 22 ms，交 perftile 包查 |
| P12d 题型和闪卡写法（后台） | 已合（28bb4e7）：一篇笔记可装多张卡（问答 `::` / `?`、作答 `:::` / `??`、选择 `(x)`、填空 `==`），认卡在 kb-domain `card.rs`；卡片 id 第一次复习时写进笔记，一次撤销和记录一起回去；新命令 `card`；review_queue / deck_cards 按卡给（输出键 `node`）。复习页四种题型样张 f66dff1 待主人看，定了另开界面包 |
| 外接 AI（bridge） | 已合：一个库一个主人（`.kb/owner.lock`），程序开着时 kb-cli / kb-mcp 经命名管道（只本机、只当前用户）把调用转给程序执行，写入进撤销历史；kb-mcp 常驻时程序请它让出。接法见 commands.md 4.5。欠：没做真多进程测试；程序开着时 kb-cli 的 chat / organize / import / export 不转发，提示在程序里做 |
| B3 导航和聊天 | 已合（7164cf3）：顶部胶囊导航 + 浮动聊天面板（会话名作标题、过去的对话、选取几轮、收起圆钮带黄点），摆放在 layers.rs 每层一个函数，见 restyle-v3.md 1.11；board_bar dpr 重复已修。开机页 `page::START` 等主页做好改成“主页”。欠：黄点等收集盒数据；聊天面板只一档宽 272 |
| perftile 远看平移 | 已合（a487cfe）：平铺一万张全景平移 P99 约 4 ms（原 14–22），已纳入 perf-gate；`[lod] flat` 以下只画平涂直角块，渲染器并同色直角填充，命中去掉 R 树，见 restyle-v3.md 2.11 |
| S4 搜索浮层 | 已合（d97b28c）：导航放大镜 / Ctrl+F / Ctrl+K 叫出，白板右上搜索框删了，结果带摘要，见 restyle-v3.md 1.13；chatkeep 补了"会话"组、区域签和种类图标。欠：命中下划线不能单独设淡色 |
| P12b 闪卡首页 | 已合（4a93df3）：卡包画成文件夹、悬停右栏浮出这包的卡、点文件夹开始复习（入口 `Recall::study`，复习页归 P12c）、进包网格，见 restyle-v3.md 1.14。欠：拖卡进包和多选、新卡 / 新卡包输入、⋯菜单、FLIP 和翻面动效、左栏滚动；缺按问答搜卡的命令、卡包封面照片字段 |
| S1 沉浸编辑页 | 已合（c3911dd）：打开笔记时导航、聊天、白板退下只剩纸（720 宽），左上返回 + 路径、右上⋯、状态行；＋ / Ctrl+Alt+N 开收集盒里的空白纸，纸底三颗记录钮；统一入口 `PageView::open(node, Origin)`，见 restyle-v3.md 1.15。欠：⋯菜单和记录钮只到 `page_shell_todo`；空纸关掉卡也留着；纸下的笔工具条等页上画（E5）；引文竖条等块画法未换 |
| chatkeep 聊天收纳 | 已合（e2a1b49）：新命令 `keep`（聊天几轮 → 一轮一张草稿卡，进收集盒，或另建一块白板排成网格，一次撤销）、`search_chat`（扫会话标题和消息）；search 结果带 kind 和 region |
| VW2 视图出数和骨架 | 已合（3728cec）：后台出数（kb-app `views.rs`，`kb_command::view_feed`），组件画法分派（kb-scene `components/view/`，加画法 = 新文件 + 表里一行），列表、表格两种；点格子 / 拖卡进视图写属性，一次撤销。见 views.md。欠：性能一段 `views_pan` 未跑（机器忙）；行拖起来、表格滚动归 VW4 起 |
| S8 个人页 | 已合（da34f26）：记录卡（总数、连续、本月、一年墨色格子、各区域分段条）、AI 卡（本月花费、按天的柱）；新只读命令 `note_stats`、`usage_days`；价目只留一份在 `assets/commands/defaults.toml [usage] prices`。备份卡按主人去掉。欠：个人页开着时白板页的回复会丢（外壳只给当前页送回复）；格子悬停不出日期 |
| S5 设置页 | 已合（82e2572）：字体、外观（暖白 / 冷灰 / 深色三张小桌面，换了立即生效）、画笔（默认笔和颜色 `[pen] default_brush / default_color`）、AI（从聊天栏挪过来，聊天栏的设置面板删了）；见 restyle-v3.md 1.17。欠：便签色、拨钮类设置没有对应功能未做；值选项用胶囊菜单不是样张的纯文字 + 小箭头 |
| VW4 看板、画廊、四象限 | 已合（d698120）：三种画法；四象限是浅槽、按 urgency / importance 摆、撞上让开，支持点亮一个目标和色签（`Feed.focus`、`Row.goal`）；视图里的行能拖（`Gesture::Row`），拖到别列 / 别象限写属性；perf-gate 过（1280 P99 6.2 / 最大 9.2）。见 views.md。VW6 要补：从子找父、沿 children 展开和完成数、出数填 `Row.goal`、换父的落点 |
| B1 白板样子 | 已合（7ca70fb）：卡（标题 19/500 均衡分行、窄卡降档、边框往里收、闪卡露边）、五种卡面 / 三档边框 / 四种标题装饰（实例覆盖字段 `face` `border` `heading`，给 B4b）、区域三种样式（浅槽 / outline / none，圆角 `$r_region` 24）、区域名 + 色签 + 张数、满版照片卡、文件夹卡、连线统一；旧皮肤退役走 skin_alias；深色两处修了；perf-gate 过（1280 P99 5.5 / 最大 6.2）。见 restyle-v3.md 1.18。欠：区域里的卡比散卡小（`[space] scale`，样张是原大）；文件夹按屏上大小自动收起；卡纸齿纹没做 |
| VW3 自建页面 | 已合（39c9448）：region 表加 `page` 列（模板名），`update_page`（建 / 改名 / 删页、加块 / 拿掉块，一次撤销），挪块改大小走 batch move；页面固定比例竖滚、吸格、往下推、拉角改大小；主页是第一张（`assets/pages/home.toml`，第一次打开自动建），开机先看主页；别的页从主页底部"我的页面"进。见 views.md。欠：页面改名界面、块内容点开改、页上笔迹；1280 宽时整页缩到约 0.77 倍字偏小；home.toml 是最小一份，样张四块等 VW8 |
| 对照样张清单 | [review/2026-11-26-visual-parity.md](review/2026-11-26-visual-parity.md)（c467bfb）：字体、配色已对齐；差的在外壳、聊天面板、卡的构造。拆 PX1 外壳、PX2 底部工具条（B4a 后）、PX3 聊天面板、PX4 卡和连线（B2 后）、PX5 编辑页和搜索（vwrite 后）、PX6 闪卡 / 个人页 / 设置细节（P12c 后）；PX1、PX3 已派 |
| C 控件 | 已合（bee11d8）：状态按部件高度在 `[ui.state.*]` 只写一次，见 restyle-v3.md 1.10；旧部件写上 elev 才换新手感（各屏包做） |
| IN3 导入 | 已合（24476d8）：kb-import（来源、Obsidian 映射、判重、分批、取消、进度、投递口），`kb <库> import <路径>`；app 接线已做（导入按钮、拖进窗口、进度行，S3）；投递口启动仍欠 |
| IN4 附件文字进检索 | 已合（41e19d5）：fts_file、向量按页分块、`read` 的 `files` / `pages`、`search` 带 `page`；derived 版本 9。欠：一卡多附件时页码不带文件名；PDF 来源皮肤归 B1 |
| vpen 画笔小纸 | 已合（b64d28c）：粗细、透明度滑杆（按画笔各记一份）、橡皮擦大小、收藏（右键删）、调色板（kb-ui `widgets/palette.rs`：墨 + 七色、三档明度、最近用色、自选色，B4b 复用）；设置在 `[pen]`。`[draw] colors` 换成七个区域色，AI 写旧色名会被拒（旧笔迹照常显示） |
| V4 暖白、浅槽、连续曲率角 | 已合（069033f）：暖白九个 token、三套桌面 `assets/theme/styles/{warm,cool,dark}.toml`（`[look] style`）、纸上一套 token（`paper*`，深色时纸仍是象牙色）、区域改成不描边的浅槽、所有圆角面连续曲率角 k=2（`corner_path`）；perf-gate 1280 P99 7.0 / 最大 10.1，1920 P99 4.3 / 最大 5.7。欠：深色下区域槽几乎看不出、深色卡上分隔线发亮；区域圆角待 B1 定；闪卡首页的面和小块合并时先按圆弧（corner 1.0），B1 时改 |
| B4b 两级浮条和菜单 | 已合（cd5bbbb）：见第十批 |
| B2 远看三档 · B4a 手势 · B4c 子白板和聚焦看 | 未开始 |
| S1 沉浸编辑页 · S2a 收集盒 · S2b 托盘 · S3 导入导出 · S4 搜索（E6） · S5 设置（E7） · S6 主页 · S7 阅读 · S8 个人页 · S10a 四象限 · S10b 周历 · P12b / c 闪卡 | 未开始 |
| P12a 闪卡数据 | 已合（4831ca1）：卡包 / 子卡包 / 颜色 / 闪卡标记 / AI 待收卡都在属性里；命令 deck_create / deck_edit / deck_delete / deck_move / flashcard / propose_card / accept_card / reject_card，只读 decks / deck_cards；review 只收三档；复习要先做成闪卡；收集盒查询排除卡包和闪卡。欠：拒过的 AI 卡没记，可能再出 |

### 全库审查修复（2026-11-26 深夜起）

**收尾（全部合完）**：rulesfin（R9 跳测试模块、R10 / R12 / R14 / R28 转红、R2 清零、CRLF 全转 LF、基线 163 → 106；黄项只剩 R11 界面线程读盘 9 条、R22 3 条、R15 冻结 43 条）、perfhang（深层摊开是死循环：极大的框缩到最远仍占屏 0.42 倍、永远退不出去，真窗口里也会卡在框里——改成缩到最远就退出、最远不进入；卡包网格可滚、只摆只画屏上一屏，两千张 34–39 ms → 2 ms）。perf-gate 全过：1280 白板 P99 2.0 / 最大 3.4，1920 P99 2.4 / 最大 3.0，盖页各段最大 ≤ 2.4，视图最大 7.8（负载 18–20%）。欠：深层摊开一段因地图档不展开框，量不到"全部摊开、只靠 budget 封顶"的最差情况，要另设场景。

五份报告：review/2026-11-26-topdown2-{A,B,C,D,E}.md（A 红 5 黄 12、B 红 4 黄 17、C 红 2 黄 14、D 红 2 黄 15、E 红 3 黄 17）。协调者已修 B5（假数据实例没按 id 排，646f847；`--fake --shots float` 不再 panic，之前 perf-gate 量的快照不合规，修完重跑）。
- 第一波（先修红，文件不重叠，从 main 646f847 开）：`overlays`（A1–A7、A11、A13、B1、B6、B7、B14：盖层页一张表 + 导航只有一个写者，A / B 两份报告同一结论）、`cmdremove`（D1–D3、D15、D16）、`eorg`（E1–E3：整理出发集合只留"上次整理后变过的卡"，要点独立开关）、`eret`（E4、E18：检索索引按卡分组、不长拿读锁）、`chipview`（C1–C3、C5、C9、C11、C13、B12）、`eimp`（E6–E8）。
- 第一波已合（main a8a0640a 前）：overlays、cmdremove、eorg、eret、chipview、eimp；第二波已合 esmall、etests（64 → 42 条、28 个测试程序 → 3 个）、dataslim（只差 notes::Edits 累加器，改 nest 风险大没做）；全部测试 175 过 0 败。规则编号撞了三次，现在 R16 视图样式、R17 / R18 删除只归用户、R19–R21 导航单写者 / 盖层页 / 层常量、R22–R24 属性查找 / id 位移 / 命令字面量。在跑：prims、boardslim（A8–A10、A12、A14–A17）、pageperf（B2、B4、B12 收集盒、B13、B19、B20）、themeslim（E10–E16、B3）。
- 再合（main 14fcf9e7 前）：prims、pageperf、boardslim、themeslim、fields（Esc 统一"保存后关掉"，开关 `ESC_SAVES` 在 egui_layer.rs，主人没答前协调者按推荐定）、popmenu、paintonce；全部测试 177 过 0 败。规则编号又撞三次，加了编号查重（红）。shotkit、pagekit、boardsplit 也已合（main e5725a4e）。之后：perf-gate"深层摊开"一段几次跑都卡住（paintonce 前就卡过，不是它引起的），开 `perfhang` 查；脚本规则收尾（R9 跳过测试代码、R10 / R12 转红、R14 登记线程、CRLF、各黄规则清完转红）；文档句子统一补；全套测试 + perf-gate。
- 第二波原排（等第一波）：`boardperf`（A8–A10）、`shellslim`（A12、A14–A17，拆 ops.rs）、`inboxperf` + `pageperf`（B2–B4、B13、B19、B20）、`pagekit`（B8、B9、B16 共用画法小件）、`popmenu`（B11 一个浮起菜单）、`fields`（B10 一个单行输入框，Esc 意思等主人定）、`paintonce`（C4、C12 组件画一遍同时出命中）、`prims`（C7–C10）、`domain-props`、`cmd-dedupe`、`store-trim`（D4–D14、D17）、`E-theme`、`E-ui`、`E-load`、`E-small`。
- 第三波：`boardsplit`（C14、C6、C15 拆 Board::frame）、`shotkit`（B17、B18 截图工具箱、bench 加盖层页一段）、`E-tests`（kb-cli 测试合一、删超出规矩的）、脚本规则合一包（各报告建议的规则 + R9 跳过测试代码 + R10 / R12 转红 + R14 登记线程 + CRLF）。最后全套测试 + perf-gate。
- 又合：shotkit（截图两遍一样、bench 加盖层页一段）、pagekit（页面画法小件 `paint.rs`）。
- 欠账：dataslim 没做 `notes::Edits` 累加器；fields 表格格子 Tab 不跳下一格；popmenu 底部工具条"⋯"小菜单是第四份行画法，没并；pagekit 的 B16（导航亮哪一行）已由 overlays 的 `Nav::mark` 单写者覆盖；pageperf 的 B20 只做了 places 一次；paintonce 周历 Slots 每帧克隆 days；cmdremove 部分成员的 fit 笔迹挂在同次被删的框里时会多出一条挂靠改动（罕见，已知问题）；shotkit 闪卡包两千张每帧 26 ms 超门槛，perf-gate"深层摊开"一段卡住，待 perfhang。
- 已按推荐定：编辑时按 Esc = 保存后关掉（`ESC_SAVES` 在 egui_layer.rs，一处可改）。

### 全库审查（2026-11-26 深夜）

第十三批全部合完（main 023ad5b），全部测试 190 过 0 败。B4c 已合：聚焦看（双击 / 回车 / 右键"打开"，FLIP + 墨罩，同一份排版和打字，展开进编辑页）、子白板飞到铺满再交叉淡化，见 restyle-v3.md 1.33；欠：聚焦看改标题（E3 只改正文块）、深色卡面字色。功能队列做完，按主人要求开全库自上而下审查，5 路并行只读：A kb-app 外壳和白板、B kb-app 各页、C kb-scene、D 数据核心（kb-domain / store / command / layout / graph / settings）、E AI / 导入 / 阅读 / 渲染 / 控件 / 主题 / 脚本。结论各写 review/2026-11-26-topdown2-<字母>.md，之后拆修复包 → 全套测试 + perf-gate（机器空闲时）。

### 第十三批（2026-11-26 夜派）

第十二批全部合完（main f9c9c34）：regioncolor、cleanup10（R9 转红、新规则 R15 黄，基线 43 条，清完转红）、S2b 托盘（欠：松在托盘里没有飞回动画、收起那 .18s 工具条和托盘重叠一瞬）、S3 导入导出界面（欠：取文字墨点、卡落入动画、蒙层不盖导航、数字不等宽）、E5 页上画（纸没加宽，页边 84 写长批注会被截——纸宽待主人定）、boardwire（欠：留白没有悬停预览，要重排整块白板）。已合：P11b（c92da68）：目录 + 卡片流页 `list_page/`，入口在面包屑右端小圆钮；欠：目录里拖卡换家、目录选中一层后切到白板进到那个框、卡变高。VW5（c53ef89）：月历、日历、时间线，日期窗口翻页（`Hit::Nav`，界面状态不存），查询加 `due ge/le` 窗口两头；欠：时间线条两头不能拖、卡丢到月格 / 日列只写日期丢了时刻、时间线只按 `due` 过滤、块菜单"怎么排"选日历只给周视图。T6（ad210bd）：每卡一行要点，和写概念同一个请求（`organize_concepts.rs`），只在每日整理时生成；欠：要点跟着 `[organize.hidden] enabled` 一起开关（应各自独立，留给全库审查）。VW8b（c6996e6）：主页块 ⋯ 菜单、自建页改名、进度行点了聚焦、待确认行淡出；主页顶行是日期，没有改名入口。VW7（618cb3b）：`sheet` 数据、`update_sheet`，画法和视图表格共用，点格子单行输入，边上 ＋ 加行加列，页面"填表"块；欠：白板上没有加表格 / 视图的入口、列头不能点着改、Tab 不跳下一格、日程页不开格子编辑。在跑：B4c `vsubboard`。P16"视图怎么存"已由 VW2 / VW3（component、region.page）覆盖，不另开。欠账记一条：`--fake --shots float` 会 panic（截图挑的卡不在假数据里）。

### 第十二批（2026-11-26 夜派）

第十一批全部合完（main e791899）：HC2、HC3（悬停小底显示理由，隐藏联系线同样）、PX2 底部工具条（`toolbar.rs`，位置 `layers.rs toolbar`；选取 · 画笔 · 文字 · 便签 · 框 · 图片 ｜ 撤销 · ⋯；手绘工具进 ⋯；新建卡片钮删，双击空白建卡；框 = 把选中的卡收进新框，一次撤销；和样张不同：画笔钮画当前笔的样条，只有选取涂黄）、chatroute、S10b 周历（`calendar` 画法周视图，`[week]`，日程页本周档 = 待安排 + 周历，并回 `UserPages::fixed`）、S7 书架和阅读页（部分：框区域摘、右边换白板、读到哪、目录、问这本书、拖选区上板、出处行可点、摘时飞走动画没做）。协调者顺手修：主页 / 日程 / 闪卡 / 设置 / 收集盒 / 书架盖住白板时，白板的面包屑、工具条、浮条、张数都退下（`covered`）；面包屑相邻同名只留一格。worktree 从 main e791899 开：`regioncolor`、`boardwire`（含留白入口收进 ⋯）、`cleanup10`（含 kb-app 摆放文件字面量的脚本规则）、S2b `vtray`、S3 `vimport`、E5 `vpageink`（纸不加宽，页边笔迹用纸现有的边距；纸宽是主题数，以后可改）。

之后的队列（主人 2026-11-26：全部自动做完，再做一次自上而下的全库审查——精简、屎山、散落、解耦、bug、性能）：B4c 子白板和聚焦看（boardwire 后）、P11b 目录 + 卡片流页、VW5 月 / 日视图和时间线、P15 表格组件、P16 视图页面和存法、S7 余下、VW8 余下（块的 ⋯ 菜单选来源画法、页面改名）、T6 每卡一行要点（和写概念并成一个请求）、欠账清单里能顺手的；然后全库审查（按 crate 并行只读）→ 修复包 → 全套测试 + perf-gate。

### 第十一批（2026-11-26 夜派）

第十批全部合完（main cd5bbbb），全部测试 180 过 0 败；批审在做（review/2026-11-26-batch10.md），chatroute 已合：聊天面板 `ChatPane` 归外壳 `App`，借给各页（`Cx::chat`），回复在 `App::reply` 一处按种类分派，个人页带聊天面板，别的页点链接回白板（`Opens::Jump` / `Focus`）；欠：个人页上新对话没有当前区域，待整理张数只由白板页刷新。批审已做（19aa395）：红 R2 / R3（写概念第一次会给全库写、出错停掉整次整理）连同 Y1 / Y6 并进 HC2；Y8（日程页另一套页面循环、拖动中旧下标）并进 S10b，先把日程页并回 UserPages（`fixed`）。排在本批之后：`regioncolor`（R1 区域色两条规则对不上 + Y4 搜索结果带 TOML 原文、每帧解析）、`boardwire`（Y2 卡页脚 ⋯ 点不了、Y3 白板上待确认点钮没反应、Y5 每帧分配、Y10 `prop::LOCKED`、Y11 删除 / 换页后菜单和连线不关；留白档（pad）入口：主人 2026-11-26 定"留一个，但收起来"——放进浮条"⋯"里一项"留白"，点开原地展开几档，不进一级钮；等 PX2、chatroute 合了再开）、`cleanup10`（Y7 字面量进主题并补 check-rules、Y9 grain / pad 死数据和过期文档）。worktree 从 main fc88667 开：HC2 `hc2`（编译目录 `px1`）、HC3 `hc3`（`vwrite`）、PX2 `px2`（`vfar`，新建便签钮挪进底部工具条，手绘工具条并进来）、`chatroute`（`vreview`：聊天面板一个主人，回复不丢，个人页带聊天面板）、S10b `vweek`（`vw6`，日程页"本周"）、S7 `vread`（`px3`，书架和阅读页）。

### 第十批（2026-11-26 夜派）

- PX5 已合（4ac75eb）：编辑页元信息行末区域色签、引文改 2px 区域色竖条（旧大引号和"第一处红"删了）、照片圆角 `r_photo`、"⋯"；搜索面板离顶 12vh（`[ui.search_at]`）、卡行区域色签、笔记行文档图标。欠：元信息"地点""标签"缺数据；搜索面板固定高 576，窗口矮于约 680 出屏；`me_page::region_color`、`chat/view.rs` 和新 `Theme::region_solid` 重复，待合一；`--shots page` 里路径空着没查。
- S10a 已合（fbb61da）：日程页是系统页 `plan`（`assets/pages/plan.toml`，`Snapshot::SYSTEM_PAGES` 不进"我的页面"），上两栏长期 | 中期（board 画法，查询 `horizon has …`），下四象限（`importance exists` 且 `done ne true`）；点亮一串、拖卡换父都在 kb-app `plan_page/`；四象限纸改凸起（`$plate` + `[elev.tray]`）；本周档空着等 S10b。白板和页面共用落点规则 kb-scene `components::{hits_at, drop_in, parent_in}`。
- VW8 已合（bb90941）：主页四块（今天 / 待确认 / 学习进度 / 最近），来源 `progress`、`waiting`，画法 `todo`、`proposals`、`bars`，`View.limit`，块名 15/500 带张数（token `t_block`）。欠：提议行的动作小字、"最近"相对时间（快照没更新时间）；色签颜色按白板 id 取不是区域真色；summary 里 waiting 视图张数恒 0。
- PX4 已合（ae7cd03）：卡页脚是皮肤数据 `foot`（出处 · 链接图标 + 线数 …… ⋯；照片 = 名字 …… 日期），批注数缺数据不画；`[edge] corner` = 14；连续角不改半径令牌，`corner_path` 把半径当圆弧观感值（k=2 铺开 ×1.84）。欠：卡上 ⋯ 只画了，点击没接。
- HC1 已合（be9954b）：概念表 `concept` + 整理开头写概念（T6 没建，所以是单独一个 routine 请求，T6 来了并进同一请求）；`[organize.hidden]` 多一个 `batch = 30`。
- B4b 已合（cd5bbbb）：两级浮条（kb-app `float_bar/`，选项在主题 `[float_bar]`，预览 `Ui.preview` 只在内存）、右键菜单 `board_menu` 和"⋯"同一份清单 `board_act`、选中文件夹 / 区域右上"进入"圆钮、新建便签（N 或右下圆钮，卡面便利贴 + `[global] sticky`）、字号三档 `[text.*]`、自选色 "#rrggbb"（`Theme::family`）、区域封面线图只在用户挑过才画、命令 `delete`（只归用户）/ `duplicate`、`place` 带 `style`、Delete / Backspace 删选中、Esc 顺序在 nav.rs 一处。欠：换级宽度向两边长 200ms 没做；复制后选中不改到副本；默认值展开后不高亮；`NodeStyle.grain` / `[frame] grain`、留白档 `pad` 数据还在没入口。

包（worktree 都从 main 8c61886 开）：S10a `vplan`（编译目录 `vw6`）、PX4 `px4`（`vfar`）、PX5 `px5`（`vwrite`）、PX6 `px6`（`vreview`）、B4b `vfloat`（`vgesture`；新建便签钮先放白板右下，PX2 再挪进底部工具条）、VW8 `vw8`（`px3`，只做主页；`plan.toml` 归 S10a）；隐藏联系设计（只改 organize.md）。PX6 已合（32da02e）：闪卡首页 / 卡包页顶行、网格卡页签、开始钮、设置画笔名；欠："＋ 字体文件"导入流程、首页时长 / 连续天数（缺数据）、卡包页 ⋯ 菜单；`books::tests::pdf_page_reaches_the_image_cache` 在 px6 上失败，批末全套测试时核是不是旧的。
下一波：PX2 底部工具条（B4b 后）、`chatroute`；脚本规则：kb-app 摆放和外壳文件里的字面尺寸 / 颜色也查（先黄，基线冻结现有的），第十批合完再加，免得和在跑的包撞（主人 2026-11-26 要以后好改布局、好加功能）。协调者定：PX6 不加新字体文件（许可和体积没定）。

隐藏联系设计已合（a5a6b04，organize.md「隐藏联系」）。包：SIMP 找近邻逐段查（kb-retrieval `nearest.rs` `hybrid.rs`）（已合）→ HC1 概念表和写概念（kb-store `concept.rs` `schema.rs`、kb-domain 存储接口、kb-ai `organize_concepts.rs` + `organize.rs` 一行、`[organize.hidden]`；和 T6 谁先都行）（已合，be9954b）→ HC2 找卡对和提议（已合，连同批审 R2 / R3 / Y1 / Y6）∥ HC3 理由显示（`edge_bar.rs` 小底显示理由；线和普通建议一样，主人定不区分）。

### 主人试用修复（2026-11-26 晚）

每包一行，已合。
- **页底**（6c4c893f、f43fa871，协调者）：盖层页的底由外壳整窗铺一次（`layers::cover_back`，主题 `[ui.cover_back]`），同时挡指针；各页不再自己铺底、不再 claim。修：主页左上角、设置页、闪卡页透出白板；设置页点穿到白板。已合。
- **framepick**：展开的框单击名字或框身空处都选中，拖了就移框；远看单击名字不再飞进去（删 `Action::Fly`），进框只剩双击 / 回车；Shift 拖要从框外空白开始。已合。
- **floatlabel**：浮条一级钮 = 当前值小图 + 底下两字名字（颜色 / 卡面 / 边框 / 标题 / 字号 / 风格 / 封面），`[ui.float_btn]` size、band。已合。欠：卡面透明时小图只是淡色一块。
- **setfix**：`board_steps::create` 不再写 `"kind": null`（整批作废，双击新卡、便签都建不出来）；取色板按下区域外扩手柄半径（`Ui::drag_grab`），角上能抓到纯黑纯白。设置页下拉没找到毛病（推测是点穿，已由页底挡指针修）。已合。
- **toolfix / toolfly**：新建镜头不瞬跳；落点在展开的框里就建进那个框（`canvas::frame_at`，同拖进文件）；远看新建平滑飞到卡片级（`camera::fly_to`，同进框那段飞）；编辑只在当前空间不再装着这张卡时结束（删 `Edit.space`）。框 = 收选中的卡；没有空框；子白板 = 框。已合。
- **shelfempty**：书架顶行"＋ 加书"，没书时中央虚线空书位，选 PDF 走 `Request::Import`。已合。
- **folderpile**：地图档区域一叠固定屏上大小摆在框中心（`cover::place`，`[frame.cover] max = [200,168]`），图标在上、名字最多 3 行居中、张数在下，字号取放得进的最大一档、不出界；进出地图档那帧不过渡（walk.rs）；新截图组 `--shots pile`。已合。
- **restore**：还原窗口时尺寸没变不重建交换链（AMD 780M 重建后取帧卡 2 秒、连着几次 ≈ 8 秒）。已合。欠：核显上真改大小（拖边、最大化）偶尔仍卡 2 秒；换独显能消，但离屏 bench 独显"平铺一万张全景平移"P99 16.2 没过，没改默认。

### 主人试用修复第二轮（2026-11-26 夜）

每包一行。
- **selectdrag**（34f00a10）：卡、区域、子白板先选中才能拖；按在没选中的东西上拖 = 拖空白（平移，Shift 框选），没拖就松手才选中；规则只在 interact.rs `press`。
- **untitled**：新卡空标题，显示规则只有 `Theme::shown_title`（kb-theme untitled.rs，`[global] untitled`）；create 的 title 可空；`Node::gist`（没标题用正文第一行，给 AI / 整理）；空卡结束编辑自动删（`Request::Discard`，`History::fold` 不留撤销项）；普通笔记不写功能名；光标按 `[ui.page_edit] blink` 闪。欠：远看中间档没标题写正文第一行（未统一）；搜索词含"标题"时"无标题"里那两字被加粗。
- **pagetitle**：编辑页和聚焦看的大标题能改（`Request::Retitle`，同正文的撤销合并）；用户清空标题也写（patch：User/Cli 空串 = 清掉，AI/MCP 空串当没给；清掉或从空起名不改双链）；"＋"空纸离开发 `Discard(node)`，空不空只在命令线程 `ops::empty` 判；`delete` 加 `nodes`。
- **mapzoom**（0d774d27）：远看框中心和大小同框、缩放不挪；逐框收成一块（框里多半卡的整句标题字号 `measure::fit` < `[lod] read`，带回差 `band`，walk.rs），块 = 框自己的矩形，名字取放得进的最大字号；远看白卡 + 区域色条（`[lod] strip`）；远看框只有摊开 / 收起，不出微缩；远看连线一对框一条（lift.rs 按远看分键，`[edge.far]` 墨 25%）；缺图（`Renderer::missing_images`）时远看退回白卡 + 色条 + 标题、近看 `[photo]` 淡墨图片线图；子框名字签压到外框签时外框签往上让。删 `cover::place`、`[lod] title_px`、`title_chars`、`$ink55`、`$w_link_far`。欠：示例库 y≈8000 有 6 条两点钢笔线（像测试残留）。
- **toolbar2**（c5065a3c）：工具条 选取 · 画笔 · 文字 · 卡片 · 白板 · 图片 ｜ 收集盒 · 撤销 · ⋯，只有图标、悬停出名字（kb-ui `hover_tag`，`[motion] tag_delay`，名字 `[toolbar] tags`）；卡片 = N，再点出卡面菜单（`[float_bar] faces`，pop_menu），选的卡面用于之后新卡；收集盒带待整理数（`badge`），点了 = I，对话栏"n 条待整理"删；托盘升起时工具条坐在托盘上面。欠：白板钮没选中时什么都不做——空白板等 PD 的 `form` 列（pd1b）落地后做。

### 交接（2026-11-26 晚，给接手的协调者窗口）

- **今天合完**：bridge、B3、perftile、S4、P12b、S1、V4、chatkeep、VW2、S8、vpen、S5、VW4、B1、VW3、PX3（聊天面板）、VW6（目标层级、`reparent`）、vwrite（编辑跟随滚动、Shift 选、往返保真、E4 插图，加了 rfd 0.17.2 选文件）、B2 vfar（远看三档、区域里卡原大、区域 = 微浮大卡纸）、P12c vreview（闪卡复习页）。main 编译、check.ps1 全绿。
- **后来又合**：PX1 外壳补齐、B4a vgesture 白板手势（+ vgfix 截图坐标）、S2a vinbox 收集盒页（聊天状态行接上待整理张数）。外面没有分支了。
- **B4a 留下的手感问题**：按住拖时抬 3px、尺寸小签跳格的轻跳没做；尺寸小签靠窗口右下边会被裁；小锁 12px 是否太小；区域不能改大小（要改 kb-layout）；"按下到最上层"只在选中时。S2a 留下：柜身内边距 24、色签 14×8、黄点 8（为过 check-look 改了数，ui-redesign.md 表里还写 22、14×7、7，下次碰到改表）；导航点收集盒、照办、撤回只编译过。
- **接着派**（编译目录用 `Z:\rust\target\slot1`–`slot6`，最多五六个并行）：S10a 计划页（VW6 已合，接 `Views::set_focus`、`Hit::Parent`）；PX4 卡和连线 + 圆角调大 + 坐标面改微浮纸（B2 已合）；PX5 编辑页 / 搜索细节（vwrite 已合）；PX6 闪卡 / 个人页 / 设置细节（P12c 已合）；PX2 底部工具条（B4a 后）；B4b 浮动条（两级、调色板、新建便签钮 N、便签色可调 / 跟区域）；VW8 主页内容；B4c、S7、S2b、S3、S10b、E5 照旧。
- **主人 2026-11-26 新定**：
  - **隐藏联系（要做）**：每日整理时 AI 给新建 / 改过的卡写 2–3 个抽象概念（背后的道理或模式，不是表面话题），概念另算向量存一份；找"正文向量远、概念向量近"的跨区域卡对，作为建议关系提出（另一种虚线 + 一句理由），仍要用户确认。**概念对人隐形**：不显示在卡上、不写进笔记正文，只存在派生库里；用户只看到建议连线和理由。用 routine 模型，只算新卡和改过的卡。设计写进 design/organize.md 再拆包。
  - **找近邻改成逐段查**（协调者定）：`hybrid.rs similar` 现在只拿标题 + 第一段做查询，长卡后面的话题找不到；改成每段各查、每张卡取最像的一对、合起来排前 k。小包。
- **协调者定的默认**：远看封面的小图标现在按哈希乱挑（写作得了 ¥），改成默认不画图标、只留区域色，以后在 B4b 里给区域挑图标。聊天日期分隔要消息带时间戳（kb-store / kb-domain），记欠账。
- **攒着问主人的样子**：隐藏联系理由只在悬停时显示还是一直在线旁（线样子主人已定：和普通建议不区分）；个人页 ¥ 还是 $；主页窄窗排法；设置按钮要不要浮起；四象限标题线；画廊空卡；日期格式"周五 10:00"；远看区域名最大 16 px 够不够；浮纸阴影在 0.69 档够不够；闪卡"模糊"用波浪图标、评分钮图标和字靠左还是居中、封纸撕开淡出快慢。

### 交接（2026-11-25 晚，给接手的协调者窗口）

- **分工**：代码窗口只管代码（地基和功能）；界面窗口只做网页样张（交接见 [design/ui-redesign.md](design/ui-redesign.md)） `lab/v3.html`（视觉重做，主人一屏一屏看着改，见记忆 visual-redesign-mockup-first 和 [design/refs/owner-2026-11-25/README.md](design/refs/owner-2026-11-25/README.md)）。程序外观原先冻结；样张 j 已于 2026-11-26 定稿，按上一节「视觉重做 j」搬；功能包照常做，画法走主题数据，以后换皮不改代码。
- **刚合完（2026-11-25 深夜，第八批）**：perfz（1d726e4）、fix7a（250489a）、rfonts R6（ef07eca）、fix7s（84a0109）、E2 编辑页版面（1c70a18）、RD1 kb-reader（ecc154e）、VW1+IN1 视图数据层（ca5becf）。worktree 已清。
- **马上要做**：
  1. ~~perf-gate~~ 已过（perfz，1d726e4）：根因是 elbow 直角线每 2 像素取样、加粗字填充加描边两遍、亚像素圆角现算弧线；改后 1280 P99 6.0 / 最大 8.7，1920 P99 6.3 / 最大 8.3。剩："按键缩放"GPU P99 13.6–16.8（不算门槛，真窗口里可能掉帧），以后单独查；字形第一次出现时 vello 在界面线程外扩一次，字形多的真库没量过。
  2. ~~elbow 遗留~~：并排先后两头都看、没画的合并线不占 lane 已修（fix7s）；框里那一小段不绕：试过绕行，画面更乱，撤回，保持压在纸下。剩：只重算变了的空间（channel.rs `shortcut:`）。
  3. ~~第二次批审~~ 已做：[review/2026-11-25-batch7.md](review/2026-11-25-batch7.md)，修复包 fix7s（含上面第 2 条 elbow 遗留）、fix7a。
- **第八批收尾**：全套测试、空闲时 perf-gate；截图不确定（同一程序连跑两次 79 张里 14 张不同）开小包修；`x-id` / `x-command-args` 两个 schema 标记拿实验室副本真调一次模型确认不被拒。
- **主人 2026-11-25：整体布局之后可能大改**。派包把"里子"（数据、命令、排版引擎、命中、状态）和"外壳"（摆在屏幕哪儿）分开：里子做好，外壳每页一个小函数、数在主题里、不抠细节。画面为主的包（E6 搜索浮层、E7 设置页、闪卡页、主页看板）等主人定布局，先做跟布局无关的。
- **E2 留下的**：建议关系的确认 / 拒绝没做；元信息"改于"等 `updated`（decisions.md 2026-11-25）；面包屑区域名和框名相同时重复；长笔记每帧重排，卡了再缓存。
- **R6 留下的**：三处 `Measure` 没拿用户字体，随 E7。
- **然后按波次**：P11 E3 所见即所得已合（8bb6e9a：kb-text、行内样式、写回只换改过的块、`[[` 补全；限制：粗斜体写回成粗体、HTML 注释块会被转义、列表记号统一成 "- "、打字到屏底不自动滚、Shift+点不扩选）→ E4、E5；E6 全局搜索、E7 设置页（E1 已留 `Opens::Search` / `Opens::Settings` 待换成页面）。再 RD2（已合）、RD3（已合）、upd 卡的 `updated` 键（已合，959738e；页头"改于"归 S1）→ IN2 取文字已合（f011550：kb-reader `extract/`、Windows OCR、`extract` 表、`Vault::on_import` 排队、打开时补取；OCR 实测见 review/2026-11-26-in2-ocr.md；欠：每次打开都给附件算哈希，多了再缓存；阅读和取字共用一个 `Reader` 已由 onereader 修好）→ IN3、IN4（已合）/ RD4–6；导出（已做，见待办）；VW1–8；P12 闪卡（揭示 = 撕开盖着的纸）；B / S / M 同步备份。
- **流程**：每包一个 worktree（`C:\rust\wt\<名>`，`Z:\rust\target\<名>`），固定规矩见 anti-mess-workflow；每包简报附上 [package-rules.md](package-rules.md)（先核现状、文件范围、不做什么、交回清单）。多个包同时从零编译会把 CPU 打满，perf-gate 要等负载 < 25%。


各设计的拆包表在设计文档里，包名：restyle R1–R7（design/restyle-build.md）、RX1–3（recursive-expand.md）、CO1–3（canvas-objects.md）、E1–8（editor.md）、IN0–5（inbox.md）、RD1–6（reading.md）、VW1–8（views.md）、T1–6（tokens.md）、B1–2 / S1–3 / M0–1（sync.md）。撞车判据见 [ownership.md](ownership.md) 末节；下面的先后已经按设计交叉审查排开。

- 硬顺序（同一文件，必须一个接一个）：
  - 升 schema 的包：T1（已合）→ CO1（已合）→ T3（已合）→ RD3（已合）→ upd（已合，derived 版本 8）→ IN2（已合，extract 表不进 VERSIONS）→ IN4（已合）→ fix9x（已合，derived 10）→ VW3 → T6 → S2。
  - 主题：R1（已合）→ R2（新字段一次加齐，已合）→ R3、R4、R5、R7（已合）→ 之后才是 CO1（已合）、RX1（已合）、RX2、E2、VW2、RD4。
  - board.rs：包 18（已合）→ RX1（已合）→ RX2；RX2 在 R4 之后（共用 edge.rs）。
  - 设置：包 19（已合）→ R6 → E7；T4（已合）不和 E7 并行。
  - 其余先后（move_.rs、background.rs、window.rs / interact.rs、ink_bar.rs、check-deps / Cargo.toml、search / list / summary）照交叉审查的清单，派包时逐条核。
- 波次：
  1. 现在：包 15、16（已合）→ 这一批合起来审一次 + 全套测试 → 机器空闲时做性能包（先量基线）。
  2. 包 17、19、R1（已合）；T1、T2（已合；kb-ai 为主，可早做，T2 顺带修 tokens.md 第 0 节的潜在 400）。
  3. 包 18、R2 → R3 / R4 / R5 / R7（已合）；包 20；第一轮整体打磨。
  4. RX1（已合）→ RX2；CO1（已合）；T3、T4（已合）。
  5. P11：E1、E8 → E2、E6、E7 → E3 → E4、E5；CO2（已合）、CO3；P11 合完做一轮打磨。
  6. RD1 → IN0–IN5、RD2–RD6；T5（已合）。
  7. VW1–VW8（第一版先 list、table、board、calendar，再 matrix、timeline、tree，sheet 最后）；P12 闪卡。
  8. B1、B2；S1、S2；M0、M1。
- 协调者定的取舍：RX3 等 R2 量过再说（多半不用开）；kb-import 做成独立 crate（IN3 要给 `kb import` 命令行用，2026-11-26 改定）；视频第一版只交系统播放器，封面和时长探测等有人真放视频再做；S3 等第二台电脑真用起来再做；摘录的出处字段不用 `source`（Obsidian 常用），改名 `excerpt_at`（RD3 已改，含 reading.md）；`excerpt_at` 暂放普通属性里（`query` / `set_property` 看得见），要藏或保护再开小包加保留字段。

## P0 实验

- 状态：已合 ba786ce（`spikes/`）。三个实验和结果见 [design/spikes.md](design/spikes.md)。

## P1 骨架和画布

- 包：① workspace + `kb-domain` 类型；② `kb-theme` 读取、合并、热重载 + `kb-motion`；③ `kb-scene` 的 LOD 和节点绘制清单；④ `kb-render` + `kb-app` 窗口、平移缩放。
- 交付：打开窗口，看到 2000 个假节点；滚轮缩放、拖动平移；点 ↔ 标签 ↔ 卡片原地过渡；悬停卡片有状态变化。
- 退出：改 `theme.toml` 的颜色、渐变、圆角、阈值、动画时长、状态样子，一秒内生效；依赖方向检查通过；「负责人确认」三级缩放的样子和手感。
- 结果（2026-11-24）：做完，待负责人确认。双击 `bin\kb-app.exe`；改旁边的 `bin\theme.toml`（或 `assets\theme\default.toml`）保存后约 0.2 秒生效，写错继续用旧的。截图 `shots\p1\`（`kb-app --shots <目录>` 重新生成：两种窗口 × 六个缩放、两段级别过渡的中间帧、悬停、铅笔/干净线条对照）。依赖检查 `scripts\check-deps.ps1` 通过。渐变填充没做（P4 和毛玻璃一起）；系统"减少动态效果"的读取没接（`Motion::reduced` 已留好）。启动慢的问题已在 P2 集成时解决（Vulkan 优先，见第 1 节）。
- 状态：包 ①②③④ 已合 ba786ce。

## P2 存储和命令

- 包：① Markdown 读写 + 索引重建；② SQLite 表 + 写入线程 + 操作日志；③ `Change` 及逆操作 + 快照发布；④ 命令 `create / patch / place / move / connect / read / search / batch / undo` + `kb-cli`。
- 交付：命令行能建卡、改卡、放到白板、连关系、撤销；画布显示真实数据。
- 退出：第 10 节的四个测试通过；删掉索引表后能从 Markdown 重建出一样的结果。
- 结果（2026-11-24）：四个测试通过（数据往返、崩溃恢复在 `kb-store/tests`；撤销、并发写在 `kb-cli/tests`，因为 kb-command 不能依赖 kb-store，只有 kb-cli 同时接着两边）。与方案的出入：① `expected_revision` 是全局序号（不是单个对象的版本），命令不指定时用 plan 时看到的版本；② 双链按标题解析，标题重名的不解析（不自动猜），同名笔记晚于链接建立时要等重建才连上；③ 双链扫描在 `kb-domain/src/link.rs`（手写，不引 pulldown-cmark），改名要用它；④ `notify` 文件监听没做（不在 P2 的包里），启动时总是整库重扫重建索引；⑤ `place` 在区域不存在时顺带建区域；⑥ 同一次操作（`batch`）里不要两次改同一个对象。
- 集成（2026-11-24，审查见 `docs/review/2026-11-24-p1p2.md`）：画布显示真实数据。`kb-app [知识库文件夹]`，不写就用 `%APPDATA%\knowledge-engine\demo-vault`；空库第一次打开时经命令层写入 127 张中文学习笔记（`assets/demo/notes.txt`，四个区域、包含关系、双链、语义关系）。快照经 `kb_store::Feed` 发布，界面订阅后重画；写入线程空闲时每秒核对 meta 表的全局序号，kb-cli 等别的进程写入后画布约一秒内跟上。假数据只留给性能测试（`kb-app --fake`）。新增 `style` 命令（给实例或区域写样式覆盖）。存储：外键（推迟到提交时检查）、`busy_timeout`、`BEGIN IMMEDIATE`、`instance` 按区域索引、预编译语句、fts 按 rowid 删除；同一次操作里互相链接的笔记不论先后都能连上。截图 `shots\integration\`。
- 状态：包 ①②③④ 已合 ba786ce；审查修订和集成见 184549a、65f9a7b。

## P3 画布上动手

- 包：① 选中、拖动、框选（命中检测 + rstar）；② 双击建卡、卡片上的 egui 输入框编辑；③ 撤销 / 重做快捷键；④ `kb-ui` 基础控件：按钮、图标按钮、菜单、列表、面板、滚动。
- 交付：不用命令行也能建卡、写字、移动、撤销。
- 退出：界面上的每个动作在 `op_log` 里都有一条记录；拖动 500 张卡片不掉帧；中文输入通过 8.2 的全部条件。
- 结果（包 ①②③，fdffe52）：手势定为左键拖空白处 = 框选，右键或中键拖 = 平移，滚轮 = 缩放；双击建卡和编辑只在卡片级别生效。redo 是命令：重做 = 把被撤销操作的改动作为一次新操作再执行，同一次撤销不能重做两遍，batch 里不能 redo。建卡 = create + place 两个操作，按"一次动作"成组撤销。真窗口里的输入法和编辑框位置还没实测。
- 批审（[review/2026-11-24-p3.md](review/2026-11-24-p3.md)）：写入移出 UI 线程（kb-app 的命令线程发给写入线程，拖动松手后卡片按预览位置画到快照回来）；建卡改成一个 batch（batch 按顺序规划，`"$N"` 引用前面的结果）；AI 一轮对话发 `SessionEvent::Action`，作为一次动作撤销；边框只剩 `Pen::border` 一个入口；DrawList 有了裁剪，列表半行、面板展开过渡用上；kb-store 派生表带版本号，旧库自动重建。拖动 500 张的帧时间见审查第 19 条。
- 状态：包 ①②③ 已合（fdffe52），包 ④ kb-ui 已合（447aefa，截图 `shots/ui/gallery.png`；还没接进 kb-app，P4 包 ① 接）；批审修订见审查文档。待负责人试：拖动、建卡、编辑、撤销（真窗口里的输入法还没实测）。
- 白板外观大修（分支 ui）：卡片不再相互压住（演示库格子步长取主题 `[layout] tree`）；连线从四个连接点出发走圆角折线（`route.rs`）；每个分支一种柔和色（`[tree]`）；底部工具条居中、加新建卡片按钮，双击空白处在任何缩放都能建卡（不在卡片级时镜头先拉近）。截图 `shots/ui/before/`、`shots/ui/after/`。包含关系改画成嵌套框是下一个包。

## P3b 地图层级和地名

- 包：① 层级计算（包含关系 + 区域 → 上层 / 下一层，迟滞）；② 地名：位置、避让、字号来自主题；③ 换层淡入淡出（kb-motion）。
- 设计见 [design/visual.md](design/visual.md)「按层级显示和地图文字」。
- 交付：任何缩放下最多两层带文字；放大进入主题时子层淡入，地名按优先级避让。
- 状态：已合 c203c42，待负责人确认。截图 `shots\map\`（`--map-shots`，已删，包 20）：两种窗口 × 四种缩放、两次换层的中间帧、七种风格各两张。实验室同一个算法（`lab/archive/old-canvas/map.js`），假数据改成每簇一个区域、树边都是包含关系。

## P4 聊天和模型（闭环完成）

- 包：① 聊天侧栏，用 `kb-ui` 自绘（内容块、流式显示、Markdown 渲染、背景模糊）；② `ModelProvider` + Claude 接入 + 密钥存取；③ 会话循环、工具定义生成、活跃白板概要；④ `embed` + 聊天内白板预览纹理。
- 交付：和 AI 说话，AI 建卡、改卡、连线，白板实时变化；消息里嵌着白板；AI 的每一步可以撤销。
- 退出：连续 20 轮对话中 AI 优先改已有卡片而不是重复新建；AI 的操作全部带 `actor = ai` 和会话 id；断网、密钥错误时界面给出状态而不卡死；「负责人确认」整体观感。
- 状态：包 ②③ 后端已合（1735ec5、1cc747b）：kb-ai（Claude provider + 假模型、会话循环、工具定义由命令注册表生成、embed）、会话表、`kb <库> chat`；假模型测试通过，真 API 未实测。包 ①④ 已合（2d6d401，合并 71d70df；第三批审查见 [review/2026-11-24-batch3.md](review/2026-11-24-batch3.md)）：kb-ui 接进 kb-app（winit 事件 → `Input`，`animating` 进重绘判断），左边聊天栏（会话标题、新对话、虚拟化消息列表、用户气泡、Markdown 段落 / 粗体 / 列表 / 行内代码、流式逐步出现、工具调用一行淡字、egui 输入框 + 发送 / 停止、可收起），AI 一轮 = 一次撤销，消息里嵌的白板预览（同一个 kb-scene，按区域 / 版本 / 主题版本 / 尺寸缓存，角上标版本号，点一下右边白板聚焦到那块区域；历史版本先画当前状态），设置面板填密钥、选模型，`kb key set` / `kb key clear`。没有密钥时用假模型，角上显示"假模型"。截图 `shots/chat/`、`shots/batch3/`（`kb-app --shots <目录>`，聊天部分在系统临时目录新开的演示库里真跑一轮假模型，不碰打开的库）。没做：背景模糊（DrawList 还没有模糊图元）；预览没画成纹理，是把绘制清单裁进卡片（见 chat/preview.rs 文件头）；活跃区域只记在内存里。真窗口、真 API 未实测。

## P5 历史回放、进度、手绘

- 包：① 操作日志倒放 + 缓存，聊天里的旧白板显示当时的样子；② `progress` 组件 + `update_progress` + `ProgressRef`；③ `draw` 命令 + 笔迹绘制。
- 退出：翻到 100 条操作之前的嵌入白板，半秒内显示且内容正确；笔迹可撤销（已满足：`kb-cli/tests/all/progress_ink.rs`）。
- 状态：包 ① 后端已合（b73223d）：只读命令 `read_canvas { canvas_id, rev }`，2000 节点的库里回放 100 条约 30 ms，命中缓存约 3 ms；缓存大小是知识库设置 `[replay] cache_size`（默认在 `assets/commands/defaults.toml`）。界面已接：预览卡画嵌入时那个版本（命令线程取 `read_canvas`，取到前安静的底、取到后淡入），不是最新版时角上有"当前"小按钮切到最新版（再点切回）；截图在 `shots/p5/`。已知局限：删掉的节点，其他笔记指向它的双链关系回放后不会恢复。包 ②③ 已合（960f366）：`progress` 组件（Component trait 的第一个实现，kb-scene `components/`）+ 命令 `update_progress`（verified 只凭用户自评或问答）+ 聊天里的 `ProgressRef` 进度卡（按版本取 `read_component`）；手绘工具条（画笔、荧光笔、橡皮擦、套索）、命令 `draw` / `erase`、语义笔迹跟着成员走，设计在 [design/visual.md](design/visual.md)「组件和手绘」、[design/data.md](design/data.md) 3.3；截图在 `shots/p5b/`，第五批总览在 `shots/batch5/`。待负责人看进度卡和笔迹的样子；触笔压感没有真机试过（winit Touch 的 force）。
- 包 ④ 画笔和 AI 画画（分支 brush）：画笔是主题数据 `[brush.*]`、贴纸 `[deco.*]`（按视觉语言：墨线、淡彩只在平涂里），形状辅助（`kb-scene/src/ink/snap.rs`、`kb-domain/src/shape.rs`），AI 用 `draw` 的形状原语画批注、跟着卡走，工具条弹出画笔 / 色点；设计在 [design/ink.md](design/ink.md)，截图 `shots/brush/`。缺口：在卡里给一段文字画下划线、圈一个词，要 kb-scene 报出文字子串的位置，还没做。

## P6 关系白板

- 包：① 四种关系的连线样式（全在主题里）；② `relation_board` 组件；③ 一种布局（力导向）+ `Layout` 注册表；④ 搜索框 + `focus`。
- 包 ⑤ **聚焦**：选中一张卡按聚焦，相关的卡（默认一层，可以展开到两层，可以按关系类型筛选）平滑移到它周围临时排开（按关系类型分方向，强的靠近），其他卡片淡出隐藏，连线只画这一圈的。临时位置只在内存里，不写库；退出聚焦时原样回到原位。聚焦中可以接着点另一张卡继续聚焦，有返回。
- 包 ⑥ **连线预算**：屏幕上同时画的连线有上限（主题 `[edge] budget`，默认 150），按"和选中、悬停的卡有关 → 用户确认过 → 权重高"排序，超出的不画，或者聚合成一条带计数的粗线。数量由主题里一个数决定，不写公式。
- 退出：加第二种布局只新建一个文件加一行注册；多位置显示同一节点时，改一处正文各处同步；聚焦进出不改动任何保存的位置。
- 状态：包 ①③④⑤⑥ 已合（cacd81a；连线预算只算可见的边 33a5689；第四批审查见 [review/2026-11-24-batch4.md](review/2026-11-24-batch4.md)），包 ② `relation_board` 组件已合 e54f6b6（见下）。做法见 [design/visual.md](design/visual.md)「连线和关系」：四种关系和语义关系类型的连线样式、预算和聚合线（`kb-scene/src/budget.rs`）、新 crate `kb-layout`（`force` 整理布局 Ctrl+L、`radial` 给聚焦用——第二种布局就是一个文件加一行注册）、聚焦（F / 工具条按钮，Esc 返回，临时位置只在 `kb-app/src/spotlight.rs` 的内存里）、右上角搜索框（Ctrl+F，结果来自 `search` 命令）。相机移动是界面的事，没有加 `focus` 命令。截图 `shots/p6/`（`kb-app --p6-shots <目录>`）。地图截图的取景改成逐个方向判断整块白板放不放得进窗口（`kb-app/src/focus.rs`）。真窗口未实测；"用户钉住"没有单独的数据，整理布局时选中的卡就是钉住的。包 ② 做法：`kb-domain/src/relation_board.rs`（数据、给 AI 的概要）、命令 `update_relation_board`、`kb-scene/src/components/relation_board.rs`（布局用 kb-layout，节点复用 pill 皮肤，连线用 `[edge.<名>]`，`Component::hits` 让点节点聚焦那张卡）；聊天里的 `ProgressRef` / `SessionEvent::Progress` 改成通用的 `ComponentRef` / `SessionEvent::Component`（带 kind）；check-deps 允许 kb-scene 依赖 kb-layout。截图 `shots/rb/`（`kb-app --rb-shots <目录>`）。

## P6b 检索（RAG）

- 设计见 [design/retrieval.md](design/retrieval.md)。
- 包：① `kb-retrieval` crate、`Embedder`、`embedding` 表；② 近邻检索；③ 混合检索；④ `search` 命令改用混合检索，候选只当建议显示。
- 退出：中文同义提问能找到没有共同字词的卡片；改一张卡只重算它的块；换模型后结果仍然对应当前正文。
- 状态：后端已合（e7a652f，提前做）：`kb-retrieval`（candle 跑 bge-small-zh-v1.5，512 维；首次下载加加载约 16 秒，每块约 9 毫秒）、`embedding` 表、混合检索、`search` 命令的 `mode` 参数。kb-mcp、kb-app、kb-cli（只在 chat、search 时）都经 `kb_retrieval::attach` 接线（859ea73，第三批审查合成一个入口）。没有界面。稳健性（c9b3ad4）：下载失败按退避重试并断点续传；块键是内容哈希，插一段只多算一块；token 按字和词粗估（系数在设置）。设置合并已和 AI、主题、命令层合成一个 `kb-settings`（第三批审查）。

## P7 草稿、每日整理、MCP

- 包：① 草稿和正式的不同外观（主题里的 `[status.draft]` 覆盖）；② 每日整理会话 + 定时；③ `kb-mcp`。
- 包 ① 已合（cacd81a，和 P6 一起）：`[status.draft]` 虚线框、略淡，七种风格都配了；`[status.merged]`、`[status.superseded]` 预留为淡化。演示笔记是已确认的（33a5689，演示库按版本号重建），AI 新建的卡和整理前的草稿才是虚线框。
- 包 ② 已合：后端 d0daaed（`kb_ai::organize`、`list` / `suggest` 命令、整理用假模型、`kb <库> organize`），界面 33a5689（定时器、会话列表、整轮一撤、设置里选时间）。做法见 [design/chat-ai.md](design/chat-ai.md)「每日整理」。
- 退出：整理一轮可以一次撤销；外部 MCP 客户端能用和 AI 完全相同的工具。
- 状态：包 ①② 已合（见上），包 ③ 已合（c7700a5，提前做）：`bin\kb-mcp.exe <库>`，stdio；暴露除 chat_session、chat_append 外的全部命令（含 undo、redo）和 `board_summary`，actor = mcp。加进 Claude Code 的方法见 `crates/kb-mcp/README.md`。和 kb-app 同时开同一个库还没实测。

## P7b 自动整理

- 设计见 [design/organize.md](design/organize.md)（原则、四类整理、结构变化）。
- 包：① 候选生成 + `suggested` 关系与确认交互；② 社区发现 + 主题命名 + 稳定匹配；③ 去重合并和过时标记（新 status 值和重定向）；④ 每日整理把以上串起来，出预览和摘要。
- 退出：整理一轮可以一次撤销；同一批数据连续整理两次，第二次几乎没有改动（结构稳定）；被拒绝的建议不再出现。
- 状态：① 完成（关系 status 和来源、建议上限、确认 / 拒绝命令、淡虚线和悬停按钮）；②③④ 完成（分支 p7b2）：`kb-graph` 社区发现 + 主题匹配（迟滞），`merge` / `supersede` / `propose_topic` / `accept` 命令，status 加 merged、superseded，整理分两步、大改动记成待确认（聊天栏里一句话一个确认按钮），退出条件测试 `kb-cli/tests/all/organize.rs`。截图 `shots/p7b2/`。第五批审查后：夹在 `batch` 里的待确认命令退回，整理不碰进度和手绘，检索不出被合并的卡。真模型没试过。

## P8 打磨和打包

- 包：① 一万节点下的视口裁剪和性能；② 崩溃恢复演练、数据库损坏时从 Markdown 重建；③ Windows 安装包；④ 数据库：op_log 归档（旧操作压缩成快照点，撤销历史保留可配置的条数），中文全文检索从逐字改成单字 + 双字组合以提高相关性，定期 checkpoint 和 `VACUUM`，用十万节点假数据量一次写入、查询、启动时间。
- 退出：一万节点 60 帧；强杀进程 50 次后数据无损。
- 状态：包 ① 做了一轮（分支 perf）：视口裁剪和每帧缓存（`kb-scene/src/cull.rs`），一万节点界面线程 P50 进 16 ms（P95 在负载下还有超的）；第二轮按负责人「不能有一丝卡顿」：缓存重建、聚焦排布、聊天预览挪到后台线程（规则在 [architecture.md](architecture.md) 第 3 节），基准改成一段一万节点的使用过程，门槛 `scripts/perf-gate.ps1`（最大 ≤ 16 ms、P99 ≤ 8 ms）**还没过**，剩下的尖峰见审查文档；批量写入 884 → 154 秒（5.7 倍，接受：保留临时文件再改名，崩溃安全优先），再次打开 51 → 约 6 秒，quick_check 改成只在上次没正常关时做；数字和剩下的取舍见 [review/2026-11-24-p8-perf.md](review/2026-11-24-p8-perf.md)；包 ② 完成（分支 crash）：强杀演练 `kb-store/examples/kill_drill.rs` 两次各 50 轮全部通过；数据库损坏或丢失时改名留着并从 Markdown 重建（见 [design/data.md](design/data.md) 损坏和丢失），测试 `kb-store/tests/recover.rs`，报告 [review/2026-11-24-p8-crash-drill.md](review/2026-11-24-p8-crash-drill.md)；包 ③ 第一步已做（fb2de6c）：`scripts/package.ps1` 产出便携 zip（三个 exe + assets + 使用说明.txt，约 20 MB），默认设置和主题编进可执行文件，exe 旁边的 `assets/` 只是改了立即生效的覆盖层；第二步已做：`scripts/installer.ps1` 先跑 package.ps1 再用 Inno Setup 6（`scripts/installer.iss`）出 `dist/knowledge-engine-<版本>-setup.exe`，免管理员装到 `%LOCALAPPDATA%\Programs\KnowledgeEngine`，开始菜单快捷方式、可选桌面快捷方式和用户 PATH 里加 `kb`，卸载项写 HKCU，卸载只删安装目录、不碰知识库和 `%APPDATA%\knowledge-engine`；界面文字用 `[Messages]` 覆盖成中文（Inno 6 官方没有中文语言包）；工具装法 `winget install --id JRSoftware.InnoSetup --source winget --scope user`；还没有应用图标，快捷方式用 exe 自带图标，代码签名未做。包 ④ 已做：op_log 超过 `[store] keep_ops`（默认 10000）的旧记录由写入线程空闲时分批归档成检查点，撤销、重做、回放碰到检查点之前报「太久以前的操作，已归档」；fts 单字加双字，派生表版本 4；WAL 超 `wal_limit` 时 checkpoint，关库前空闲页超 `vacuum_free_percent` 才 VACUUM；十万节点基准见 [review/2026-11-24-p8-db-bench.md](review/2026-11-24-p8-db-bench.md)。

## P9 借鉴 MarginNote

负责人 2026-11-24 同意借鉴 MarginNote 5（理念：一张卡多处显示；AI 只提示、人来决定）。
- 包：① 标题自动链接：正文、聊天里出现已有卡片的标题（含 frontmatter `aliases` 同义词）就标出来，点开浮出卡片预览；本地匹配，不用 AI，只匹配标题；② 回忆模式：卡片只露标题，点开揭示，结果写回进度组件；③ 模式胶囊：画面底部一排小胶囊切换 记录 / 整理 / 回忆；④ 对话提示偏向引导：系统提示里让 AI 多提问、少直接给答案（复习时）。
- 退出：①一万张卡下匹配一段正文不超过 1 ms；②③在两种窗口尺寸、各缩放级别截图过。
- 状态：包 ① 聊天栏部分已合（758b96c）：规则 `kb-domain/src/title_link.rs`、一万标题匹配一段约 0.002 ms、截图 `shots\link\`，设计见 [design/chat-ai.md](design/chat-ai.md)「标题自动链接」；白板卡片正文里的链接未做（见该节）。②③④ 未开始。

## P10 嵌套空间和枢纽

- 规则见 [design/space.md](design/space.md)，施工方案见 [design/space-build.md](design/space-build.md)（为什么、比较过的做法、碰到的别的系统）。收起样子默认 B 叠纸，A 是主题选项。
- 状态：全部已合。简报已删（git 里有），每包一行：
  - ① 网页样张：`lab/archive/old-canvas/space.html`，截图 `shots/space-lab/`。
  - ② 框内坐标、`nest::follow`、`settle`：合并 3b155af。
  - ③ 两层裁剪、框和纸叠：合并 86d272b，截图 `shots/p10-3/`；perf-gate 等空闲机器。
  - ④ 进出框、面包屑、拖进框（`camera.rs` 是进出框唯一入口）：合并 c6aa06d，截图 `shots/p10-4/`。
  - ⑤ 树状图：合并 63d6f9b，截图 `shots/p10-5/`。
  - ⑥甲 关系说明 `note`、`connect` 的 `type` 可选：合并 998839e。⑥乙 连接点连线、线批注：合并 92bedeb，截图 `shots/p10-6b/`。
  - ⑦ 白板上的提议虚线框、`decline`：合并 c58d6dc，截图 `shots/p10-7/`。
  - ⑧ 笔迹和组件带 `parent`、局部坐标：合并 61a1107，截图 `shots/p10-8/`。
  - ⑨ 整理时提议拆分过大的框：合并 5c37e84。
- 退出：一万张有层级的假库在空闲机器上过 `scripts/perf-gate.ps1`（门槛见 architecture.md 第 3 节）；两种窗口、各缩放级别、进出框的截图；「负责人确认」收起样子、展开动画的手感、框和标签的样子。

- 多层枢纽算法已合（分支 pivot）：`kb-graph` 一层社区发现改成多层（space.md 枢纽怎么来），设置 `[pivot]`；整理按它提议新枢纽（含中心卡枢纽）；`kb <库> pivots --json` 按交换格式导出，`kb <空文件夹> synth cards=N` 写假库；样例 `lab/archive/old-canvas/data/pivots-10k.json`。中心卡枢纽偏多、十万张最上层合过头已调（34011d2，见 [review/2026-11-24-pivot-tune.md](review/2026-11-24-pivot-tune.md)）；建议关系 version 为空时写坏 frontmatter 已修（cba55d0）。
- 聊天里新建卡当场建议已做（分支 suggest）：一轮说完后按本地向量近邻写 `suggested` 关系，设置 `[ai] instant_suggest` / `instant_suggest_min`，见 design/organize.md 自动连接；测试 `kb-cli/tests/all/instant_suggest.rs`。`batch` 里的 `create` 也算（84f710b）；打分只用向量近邻，向量没准备好时不写，留给每日整理。

## P11 侧边导航和编辑页

- 设计见 [design/editor.md](design/editor.md)：窄图标侧边栏；双击卡片原地放大成编辑页（默认铺满白板侧，按键切一半）；所见即所得；页面上直接画，笔迹跟着段落走。
- 包：① 网页样张；② 侧边栏；③ 编辑页和所见即所得；④ 编辑页上的笔迹和段落锚点。
- 状态：① 网页样张已做（分支 editor-lab，截图 `shots/editor-lab/`）。②③④ 排在 P10 之后。
- 主人 2026-11-25 看了样张：沉闷、呆板（那是定稿之前的旧风格：无衬线字体、胶囊标签、平铺的页面）。施工前先重做样张，要求：
  - 编辑页也是定稿那张白纸：有厚度、放在桌上的一整页，像编辑设计的杂志内页。
  - 手写大标题，宋体正文，版心宽、留白多，每页只有一处红。
  - 关系写成小字，不用胶囊。
  - 工具条是安静的墨色小图形。
  - 页边能直接画画，笔迹跟着段落走（设计已有）。
  - 要补进设计的：插入图片（拖进来或粘贴，图片像照片一样贴在纸上）；排版块要有标题、列表、引文、代码、待办、分隔线，表格等 P15。
- 编辑页还要接 P11c 的导入（图片、PDF）。

## P12–P16 以后的功能（负责人 2026-11-25 同意，按这个顺序）

- **P11b 目录 + 卡片流页**：左边枢纽目录，右边一张张卡片，点开进编辑页；同一份数据，见 [design/space.md](design/space.md) 第三种视图。排在 P11 之后、P12 之前（复用编辑页和卡片画法）。
- **P12 闪卡页**：单独一个页面（侧边栏"回忆"进去，负责人定）。卡片只露标题，点开揭示，用户自评；按记忆曲线排下次复习，复习记录存 SQLite，结果写回进度组件。P9 包 ② 回忆模式并进这里。复习时 AI 只给提示（P9 包 ④）。 揭示的样子（主人 2026-11-25 定方向）：答案先盖着一张完整的纸，用户把纸撕开看答案（撕开有毛边和卷起的纸片），灵感见 [refs/owner-2026-11-25/18-paper-card-pear.jpg](design/refs/owner-2026-11-25/18-paper-card-pear.jpg)；施工前先在网页样张上做。
- **P13 主页看板**：一个页面由现有组件拼成：今天的待办、学习进度、最近的笔记、待确认的整理提议。
- **P14 日常管理**：待办卡 + "今天"页面；日期只用 frontmatter 的普通字段（如 `due:`），不加新语法。
  - 主人 2026-11-25 夜追加（先出设计 [design/views.md](design/views.md)，和 P13 主页看板一起设计）：
    - 目标分长期、中期、短期，一层收一层（长期目标下挂中期，中期下挂短期和待办），复用包含关系，不另造层级。
    - 四象限（重要 × 紧急）、时间线、日历（月 / 周 / 日）都是组件：同一批卡片按 frontmatter 普通字段（`due:`、`importance:` 等）换着看，拖动就改字段，走命令可撤销。
    - 页面可以自己用组件搭、自己排版（组件表里一行 + 页面上的摆放），自带一个默认的"规划"页：目标树 + 本周日历 + 四象限 + 今天的待办。
- **P15 表格组件**：白板组件，数据在 `component` 表，改格子走命令（可撤销，AI 能填）。
- **P16 数据库视图**：一组卡的属性（frontmatter 普通字段）按表格 / 看板 / 画廊切换着看，筛选、排序；工作量相当一个完整阶段，排在 P10、P11 之后。
- 接入方式见 [design/extending.md](design/extending.md)：页面是侧边栏表里一行 + 一个页面文件，组件是组件表里一行。

## 主人 2026-11-25 要的补充功能（都要做，先出设计再拆包）

- **随 P11 一起做**：
  - 全局搜索框：侧边栏入口，和 AI 共用 kb-retrieval。
  - 设置页：字体、主题、AI 选项集中在一处；字体选择见视觉定稿那一节。
  - 画笔种类和颜色：和调色盘共用一套纸色、墨色数据。
- **P11c 记录页 + 收集盒 + 导入**：
  - 记录页、收集盒按分类和时间看，能拖到画布上（见上面"下一步"里那条）。
  - 导入：Obsidian 库、电脑上的 Markdown、图片、PDF 进收集盒。PDF 和图片要能被检索和 AI 读到。
- **省 token 包**（设计见 design/tokens.md，T1–T6；其中第 0 节的潜在 400——白板概要每次重生成、滑动窗口删消息让思考块失效——随 T2、T5 修，优先）。已做：T1（`kb <库> usage [--days N]` 可在实验室量基线）；T2（潜在 400 已修；跨轮缓存在超过 `history_messages` 条后仍不命中，等 T5 压缩）。拆包：
  - 已有的：
    - 检索只送相关的卡；
    - 白板摘要最多 200 项（`[summary] max_items`（kb-command 设置））；
    - 每日整理只看变化；
    - 输出有上限。
  - 要加：
    - 提示缓存：kb-ai/providers/claude.rs 现在没有 `cache_control`，系统提示、工具表、白板摘要每轮都按全价重发。
    - 长对话自动压缩：旧的轮次换成摘要。
    - 工具结果设长度上限。
    - 按任务选模型：每日整理、分类这类例行活用便宜的模型，聊天和难题用强模型。放进 AI 设置。
    - 只给 AI 看、人不用看的数据（存 SQLite，不写进 Markdown，界面不显示）：
      - 每张卡一行要点：卡改了就用便宜模型重写这一行，列表、搜索结果先给要点不给全文。
      - 每个分组一段摘要：AI 先读摘要再往下钻。
      - 短编号：每次对话里把长 id 换成 `#12` 这种短号，进出工具时换算。
      - 工具结果用紧凑的表格式文本，不用缩进的 JSON；坐标取整，空字段不写。
- **画布对象加强**（主人 2026-11-25 夜，设计见 `design/canvas-objects.md`，排在定稿视觉之后、P11 之前）：
  - 框：能选框的样式（边线、标题样子）和背景（纸色、纹理、留白，或全透明只剩边框），走调色盘同一套数据。
  - 文字、图片脱离卡片，直接放在画布上（自由文字、贴上去的照片），可以进框、跟着框走、可撤销。
  - 音频、视频也能插入画布：贴上去是一张带封面的小物件，点开播放。
- **阅读和摘录**（主人 2026-11-25 夜，设计见 `design/reading.md`，排在 P11c 导入之后）：PDF、EPUB 阅读页；选一段文字或框一块区域摘成卡片，卡片记住出处，点回原文跳到原位置；摘录进收集盒或直接拖到画布。
- **整体打磨**（主人 2026-11-25 夜）：界面、导航、交互、动效、装饰、颜值逐项过一遍。换完定稿视觉后做一轮，每个新页面合入后再做一轮；用离屏截图（多缩放、两种窗口）对照定稿样张挑问题，按问题拆小包。键盘 - / + 缩放已做（board_page.rs `zoom_key`，`[view] key`）。
  - 每轮必查（主人 2026-11-25 夜）：视觉层级（一眼先看到什么、再看到什么）、大小对比、透明度和浓淡对比、对齐和间距、颜色的运用（克制，每屏一处重点红）。规则写进 `design/visual-language.md`，数值进主题数据（字号阶、间距阶、墨色浓淡阶、透明度阶），不在代码里散写；能机械查的（例如对齐到间距网格、字号只用阶里的值）写进 `scripts/`。
- **纸片墙原型（`spikes/spatial-desk/`，主人 2026-11-26）**：先把现在的程序做完；它的交互和现在很不一样，可能是另一个版本，不当皮肤搬。同一套 wgpu / vello / parley 版本；卡离墙有高度、一盏灯投影、点开时背景模糊。本机量过约 30 张卡整板平移中位 54 ms / 最差 160 ms，真要搬先做性能小样。
- **P17 备份和多设备同步**（主人 2026-11-26：先不做）：一键备份；同步方案要先比较（笔记是普通文件，SQLite 是布局和日志），不能丢数据、不能冲突。
- **P18 手机快速记录**（主人 2026-11-26：先不做）：手机上记一句，回到电脑自动进收集盒。先定方式（网页、小程序还是同步文件夹），注意隐私。

## PD 纸桌面（2026-11-26 排，架构）

主人 2026-11-26 定：原型 `spikes/spatial-desk/`（不进仓库，只在主工作区）的纸卡样子、缩放、跳转和全部交互搬进程序。和程序不同的地方原型赢，数据模型不变；原来平面的白板样子退役。设计、交互对照表、性能预算和退役清单只在 [design/paper-desk.md](design/paper-desk.md)。

**先后**（2026-11-26 按独立审查改过）：PD0（性能闸门，必须先过）∥ PD1 ∥ PD1b → PD2 → PD3a → PD3b → PD4a → PD4b → PD5 → PD6a → PD6b → PD7。

- PD0、PD1、PD1b 的文件不重叠，可以并行。PD0 没过就停，回设计改渲染方案，后面全部不开。
- 其余排成一条线：
  - PD3a、PD3b 都碰 `board.rs` 和后台缓存；
  - PD4a 拥有全部 `fly_in` / `fly_out` 调用处，PD4b 在它的结果上改手势；
  - PD6 排在白板的包都做完以后。
- **主题文件**（守 [ownership.md](ownership.md) 第 3 节第 2 条）：`assets/theme/default.toml` 和新的 `assets/theme/paper.toml` 都算共享文件，碰同一个主题文件的包不并行。
  - 纸桌面的新段（`[lamp]`、`[paper]`、`[paper.style.*]`、`[cord]`）只写进 `paper.toml`，由 PD2 建这个文件和加载层；
  - 改已有的段（`[frame]`、`[camera]`、`[float_bar]`、`[ui.*]`）在 `default.toml` 里改；
  - PD1 已在跑，`[motion.spring.*]` 照它的简报留在 `default.toml`。

| 包 | 状态 |
|---|---|
| PD0 性能闸门 | 未开始 |
| PD1 弹簧 | 未开始 |
| PD1b 框的形态（数据） | 未开始 |
| PD2 纸材质和卡面烘焙 | 未开始 |
| PD3a 白板上纸 | 未开始 |
| PD3b 垂线、钉子、笔迹 | 未开始 |
| PD4a 镜头和跳转 | 未开始 |
| PD4b 手势和打开 | 未开始 |
| PD5 浮条、工具条、卡样式 | 未开始 |
| PD6a 界面的纸（外壳） | 未开始 |
| PD6b 界面的纸（各页） | 未开始 |
| PD7 收尾 | 未开始 |

所有包共用：

- 派包固定规矩见 [package-rules.md](package-rules.md)。
- 动 kb-scene、kb-app、kb-render 的包都守不卡顿规矩：界面线程上不做和数据量成正比的活。
- 截图看各缩放级、两种窗口尺寸。

下面的行号读自 53bf9df6。原型的文件不在 worktree 里，读主工作区 `spikes/spatial-desk/src/`。

### PD0 性能闸门（Opus）

**目标**：证明 paper-desk.md 第 3 节的渲染路在一万张卡下过门槛，再搬别的。只做最小的一套，假数据驱动：

- 墙：全屏四边形，纹理按世界单位钉住，两层。
- 卡面图集：每格用 vello 画一张假卡面，再跑一遍材质着色，从原型 `shader.wgsl` 的 `fs`（第 94 行 起）挑纤维、斑块、光照三项，带缩小图。
- 静止的纸：实例化四边形，取一次图集，加解析影。
- 在动的纸：一张走现场网格（参考原型 `mesh.rs 第 173 行 surface`、`:390 live`）。
- 背景虚化：缓存的那一级，缩小、模糊一次。
- 界面：vello 透明底画在上面，合成到目标纹理。

**已核实的事实**：

- `kb-render/src/renderer.rs 第 56 行` `render` 每帧把整份清单编进一个 vello 场景，`render_to_texture` 会清整张目标（底色 `list.background`）。所以纸这一道要先画进自己的纹理，vello 画到另一张透明纹理，最后合成。
- `kb-app/src/surface.rs 第 60–92 行`：取帧 → `renderer.render` 到 `target_view` → `blitter.copy` 到交换链 → egui。
- `kb-app/src/bench.rs 第 26–27 行` 门槛 16 / 8 ms，只量界面线程；第 123 行 起另量 GPU 画完的时间，不算门槛。
- `kb-scene/src/draw.rs 第 95–126 行` 是 `Prim` 的全部变体。
- 原型慢在哪：每帧重切网格、每帧新建顶点缓冲（原型 `gpu.rs` 的 `render` 里有 `create_buffer_init`）；每像素约 20 次噪声；画面级的缓存键里有相机和每张卡的浮起高度（`board.rs` 的 `key_of`）。实测数见 paper-desk.md 第 2 节。

**文件**：

- `crates/kb-render/src/paper/`（新：`mod.rs`、`pass.rs`、`atlas.rs`、`bake.rs`、`shader.wgsl`、`composite.rs`）
- `crates/kb-render/src/{renderer.rs, lib.rs}`
- `crates/kb-scene/src/draw.rs`（`Prim::Paper`、`Prim::Backdrop` 的最小形状）
- `crates/kb-app/src/bench.rs`（`paper_` 段，量"界面线程 + GPU 画完"）
- `assets/render/defaults.toml`（`[paper] bake_ms`、`face_cache_mb`、`live`）
- 改 `docs/design/paper-desk.md` 第 3、7 节里量出来的数

**不做**：主题、kb-scene 的白板接线、交互、`surface.rs` 上屏（只离屏）、界面的纸。

**交回**：

- 7 段 `paper_` 的 P50 / P99 / 最大：1280 和 1920，`WGPU_POWER_PREF` low 和 high 各一次。
- 烘焙一张卡面的 CPU 和 GPU 耗时，缓存的显存占用。
- 结论：过没过。没过的话哪一段、为什么、退路（paper-desk.md 第 7 节）够不够。
- 离屏截图目录：近、中、远，有一张打开的卡。

**补注**（2026-11-26 独立审查后，不改上面的范围）：设计改成了按层画，每层先画纸、再画 vello，各层按顺序合成，下面的层整层进虚化。PD0 的最小那一套如果只有一层，结论照样有效；量数时请把"一帧几层、每层一次合成"的开销单独报出来。烘焙改成一帧一个 vello 场景、画进同一张图集页，按张数封顶，再用 GPU 时间戳核对。PD0 若是逐张调 vello，请在交回里写上逐张和合并的差别。

### PD1 弹簧（Sonnet）

**目标**：kb-motion 加带速度的弹簧，中途改目标不断速度；可以读速度；动作减弱时直接到终点。参数在主题 `[motion.spring.<名>]`，七组：drag、lift、tilt、open、float、zoom、far。

**已核实的事实**：

- `kb-motion/src/table.rs 第 19 行` 的 `Motion` 只有按时长走的过渡（`drive` 在 第 35 行），`ease.rs` 是缓动曲线，没有速度。
- 原型的弹簧在 `spikes/spatial-desk/src/motion.rs`，36 行。数别照抄。

**文件**：`crates/kb-motion/src/{spring.rs（新）, lib.rs}`、`crates/kb-theme/src/theme.rs`（spring 段的类型）、`assets/theme/default.toml`（`[motion.spring.*]`）。

**不做**：任何调用方。

**交回**：公开的函数签名；主题键。

**补注**（2026-11-26）：主题新段以后都进 `assets/theme/paper.toml`。PD1 已在跑，照原简报写进 `default.toml` 就行，不用挪。

### PD1b 框的形态（数据，Sonnet，和 PD0、PD1 并行）

**目标**：

- 实例加一列 `form`（空 = 子白板，`section` = 分区），走法照 `pad` 一列：
  - kb-domain 实例类型；
  - kb-store 权威表按 `schema.rs` 的 `COLUMNS` 加列（实例的版本键加一）；
  - 读写在 `persist.rs` / `sql_state.rs`；
  - `style` 命令带 `form`，一次撤销。
- kb-layout `space.rs` 的几何按形态算：
  - 分区：框的大小由内容和留白定，子 → 父比例 1（今天的 `Geometry.scale` 已是 1）；
  - 子白板：在父级里只占一张卡的大小（命令设置 `[space]` 加一个子白板尺寸），子 → 父比例 = 把内容装进这张卡的比例，`up` / `down` 用这个比例。
- kb-command 摆放用同一个函数（`settings.rs` 的 `geometry`），不另写。`propose_topic`、`place` 建的框不写 `form`，就是子白板。

**已核实的事实**：

- `kb-layout/src/space.rs`：`up` / `down` 收一个 `scale`，框的大小按 `Geometry.scale` 和 `pad` 算。
- `kb-command/src/settings.rs` 的 `geometry` 把命令设置交给 kb-layout。
- `pad` 一列经过的文件：kb-domain `instance.rs`，kb-store `persist.rs`、`sql_state.rs`，kb-command `style.rs`、`place.rs`、`propose_topic.rs`、`nest.rs`、`inbox.rs`、`keep.rs`。

**文件**：

- `crates/kb-domain/src/instance.rs`
- `crates/kb-store/src/{persist.rs, sql_state.rs, schema.rs}`
- `crates/kb-layout/src/space.rs`
- `crates/kb-command/src/{settings.rs, commands/style.rs}`
- `assets/commands/defaults.toml`（`[space]`）
- 文档句子写进交回：data.md 的实例表、canvas-objects.md 的框几何一行

**不做**：任何画法、主题、kb-scene（它照旧读 kb-layout，几何变了画面跟着变）。

**交回**：往返和撤销测试过了；新的设置键；两种形态各一张截图（`--shots`，PD3a 之前样子还是旧的，只看大小对不对）。

### PD2 纸材质、卡面烘焙、按层画（Opus，PD0 过了才开）

**目标**（paper-desk.md 第 3 节）：

- **材质补全**：原型 `fs` 的全部材质项（撕边、四边撕、花边、格子线、贴纸剪边、颜料干湿、胶带、木签、细噪点淡出）。
- **主题**：新文件 `assets/theme/paper.toml`，加载时盖在 `default.toml` 之后（kb-theme `load.rs` 加一层，kb-app `themes.rs` 的磁盘层跟着加）。内容是 `[lamp]`、`[paper]`、`[paper.style.<名>]`，至少这几种纸：便条、笔记、主题、票根、海报、贴纸、纸板、文件夹、卡堆。
- **kb-scene 两个新文件**：
  - `material.rs`：主题 → 材质记录；
  - `face.rs`：一张卡的版面图元，复用 `node.rs` / `slots.rs`；远看卡面只放大标题。
- **按层画**：`Prim::Band` 一层开始；渲染器每层先纸、后 vello（透明底），按序合成；被盖住的层整层进虚化缓存。
- **烘焙**：
  - 一帧一个 vello 场景，画进同一张图集页，再一次材质；
  - 按张数封顶，加 GPU 时间戳核对 `[paper] bake_ms`；
  - 缩放弹簧没停时只烤低档；
  - 键里带"卡上的图片解好没有"。
- **缺卡面的回路**接到所有调用渲染器的地方：`surface.rs` / `window.rs`（窗口）、`bench.rs`、`bench_pages.rs`、`shots.rs`；聊天里的白板预览（`chat/preview.rs`）出的清单同样带键。
- **子白板缩略**：它里面那一层离屏走纸这一道，键 =（子树版本、主题版本、档位），最多套 `[paper] thumb_depth` 层。
- **投影**只有一种：正交，高度变成影子偏移和一点点放大。
- `Prim::Sheet` 的材质小样。
- bench 加 `paper_theme` 段：换主题后全部重烤，量最大帧。

**已核实的事实**：

- `stage.rs` 一帧的顺序：`take_built` → `begin` → `draw`（`Board::frame`，`kb-scene/src/board.rs 第 288 行`）。
- 位图缓存（`kb-render/src/images.rs`）"缺的排队、帧末淘汰"的做法照搬。
- kb-app 里用到渲染器的只有 `bench.rs`、`bench_pages.rs`、`books.rs`、`shots.rs`、`surface.rs`。
- 主题现在只有一个内置文件：`kb-theme/src/load.rs 第 11 行` 的 `EMBEDDED`；磁盘层在 `kb-app/src/themes.rs 第 31 行`。
- 原型卡面每级缩小图都由 vello 重画：`faces.rs`，`RES`、`MIPS`。

**文件**：

- `crates/kb-render/src/paper/*`、`crates/kb-render/src/{renderer.rs, lib.rs}`
- `crates/kb-scene/src/{material.rs, face.rs（新）, draw.rs, lib.rs}`
- `crates/kb-theme/src/{theme.rs, load.rs}`
- `assets/theme/paper.toml`（新）
- `crates/kb-app/src/{stage.rs, surface.rs, window.rs, bench.rs, bench_pages.rs, shots.rs, themes.rs, chat/preview.rs}`

**不做**：白板接线（PD3a）、界面（PD6）。

**交回**：每种纸的离屏样张，近看、远看各一张；主题键；`face.rs` 的入口；`paper_` 各段和 `paper_theme` 的数。

### PD3a 白板上纸（Opus）

**目标**：

- `Board::frame` 的卡、组件、贴纸、框出 `Prim::Paper`，按层出 `Prim::Band`。
- **框按 `instance.form`（PD1b）分两种**：
  - 分区：一直摊开，三种样子：手绘线框、淡色大纸、四边胶带；
  - 子白板：一直收起，样式 `sub` = 纸板 / 文件夹 / 卡堆，默认文件夹；卡面是 PD2 的缩略。
  - 根空间的区域画成分区的样子，不再是浅槽。
- **`walk.rs`**：去掉按缩放摊开，分区一直进队，子白板一直不进。保留 `budget`，超过的画便宜纸片。
- **退役**：
  - `cover.rs`、`glance.rs` 的三档；`sheet.rs` 不再画白板的纸。
  - `lod.rs`、`Board::lod()`、`changed.lod` 换级重建、主题 `[lod]`。kb-scene 里的调用改成"这张卡用的是不是远看卡面"：`board.rs`、`board/cards.rs`、`board/edges.rs`、`components/view/mod.rs`、`cover.rs`、`frame.rs`。
- **会动的内容**由这一层的 vello 画在卡面上：视图组件的行、正在放的录音波形。
- **打开的卡摆正时**：字和光标由 vello 画在纸上，和编辑页同一份排版。
- 悬停、选中、拿起的高度是弹簧值，读 PD1。

**已核实的事实**：

- `kb-scene/src/walk.rs 第 102 行` `run` 是按屏上面积排的队列，三档门槛 `[frame] open` / `peek` / `hysteresis`。
- `board.rs 第 145 行` 是 `changed.lod` 重建，第 289 行 是 `lod::level`，第 318 行 是 `lod::far`。
- `board/cards.rs 第 184 行` 按 `[lod] flat` 画平涂块。
- `components/view/mod.rs 第 102 行` 读 `[lod] middle`。

**文件**：

- `crates/kb-scene/src/{board.rs, board/cards.rs, board/comps.rs, board/edges.rs（只改 lod 的读法）, walk.rs, frame.rs, cover.rs, glance.rs, sheet.rs, lod.rs, lib.rs, components/view/mod.rs, space.rs（只改 walk 用到的部分）}`
- `crates/kb-theme/src/theme.rs`（`sub`、`mount`、`backing` 覆盖字段，删 `[lod]`）
- `assets/theme/default.toml`（`[frame]`、删 `[lod]`）、`assets/theme/paper.toml`（分区、子白板的纸）
- kb-app 里读 `theme.lod` 的截图文件：`board_shots.rs`、`toolbar_shots.rs`、`paper_shots.rs`。kb-app 别处的 `lod` 调用归 PD4a。为了编译过，PD3a 先给 `Board` 留一个过渡的 `far()`（"当前缩放下多数卡用的是远看卡面"），PD4a 删。

**不做**：线（PD3b）、交互（PD4）。

**交回**：`--shots` 各缩放级、两种尺寸；perf-gate 的 `paper_` 段。

### PD3b 垂线、钉子、笔迹（Opus，PD3a 之后）

**目标**：

- `Prim::Cord` 和它在 kb-render `paper/` 里的带状网格管线（绳、钉子、胶带、笔迹共用）。
- 新 `kb-scene/src/cord.rs`：从两头的固定处垂下一根线，路上两道小弯，带最小粗细。参考原型 `board.rs` 的 `sag_path`，数重设。
- `lift.rs` 换代表保留，合并线 = 更粗的绳；建议的线是灰色虚线绳。
- 跨层的线（一头在浮起的板里）画在最上面那块板的那一层。
- 双击线写的批注画成系在绳上的小纸签。
- 笔迹画成带状墨迹（参考原型 `mesh.rs` 的 `inked` / `ribbon`）。
- 退役：`channel.rs` 和 `space.rs connect` 里的走线计算、`anchor.rs`；`bend` 只存不画。

**已核实的事实**：

- `board/edges.rs` 是连线这一遍，两头都是这一帧画出来的矩形。
- `edge_hit.rs` 按上一帧画出来的线做命中，改成按绳的折线命中。

**文件**：

- `crates/kb-render/src/paper/`（带状网格那部分）
- `crates/kb-scene/src/{cord.rs（新）, board/edges.rs, edge.rs, edge_hit.rs, route.rs, channel.rs, anchor.rs, lift.rs, ink/paint.rs, draw.rs}`
- `crates/kb-scene/src/space.rs`（只改 connect）
- `assets/theme/paper.toml`（`[cord]`）

**不做**：连线的手势（PD4b）。

**交回**：截图；退役了哪些文件。

### PD4a 镜头和跳转（Opus，PD3b 之后）

**目标**（paper-desk.md 第 4 节表里的缩放、子白板、Esc、面包屑、搜索跳转几行）：

- **缩放**：弹簧，钉住鼠标点，范围 `[camera] zoom`，最小 = 当前板放得下；看得清的缩放 `[camera] read`。
- **浮起的这一叠**：`Camera.path` 改成浮起的这一叠，可以压一层、弹一层、一次摆好。
  - 浮起的板后面虚化，越深越低、越小，露出下面一层上沿。
  - 浮起的板里也能缩放、平移，只有一条裁剪规则：里面的东西裁在这块纸里。
  - 点板外：先取消选中，再点一次放回。
- **Esc 和右键**是同一件事，顺序照原型，前面加盖层页和搜索浮层。右键菜单这一步删掉（`board_menu.rs` 文件归 PD4b 删）。
- **面包屑**：点一节放回它上面的几层。
- **跳到卡**（搜索、聊天链接）：一次摆好浮起的那一叠，镜头对准，选中。
- **退役**：`subboard.rs`、`follow`、`fly_in` / `fly_out`。全部调用处都归这个包：
  - `board_act.rs`（`Act::Enter`）、`canvas.rs`（进框两处）、`intents.rs`、`nav.rs`；
  - 截图：`camera_shots.rs`、`focus_shots.rs`、`full_shots.rs`、`page_shots.rs`、`tree_shots.rs`。
- **kb-app 里 `lod` 的调用**改成卡面远近或 `[camera] read`，并删掉 PD3a 留下的过渡 `far()`：`canvas.rs`（两处）、`interact.rs`（两处）、`nav.rs`、`board_page.rs`、`chat/preview.rs`。

**已核实的事实**：

- `camera.rs`：`follow` 在 第 119 行，`fly_in` 在 第 147 行，`fly_out` 在 第 172 行。
- `stage.rs` 的 `draw` 里有 `CrossFade`。
- `nav.rs 第 25 行` 是 `escape`。
- `board_page.rs 第 312 行` 右键开菜单，第 324 行 是滚轮，第 576 行 读 `board.lod()`。
- `fly_in` / `fly_out` 的调用处：`board_act.rs 第 72 行`、`canvas.rs 第 136 行`、`canvas.rs 第 152 行`、`intents.rs 第 76 行`、`nav.rs 第 38 行`；截图 `camera_shots.rs 第 113–121 行`、`focus_shots.rs 第 60–86 行`、`full_shots.rs 第 203–205 行`、`page_shots.rs 第 172 行`、`tree_shots.rs 第 49 行`。
- `lod` 的调用处：`canvas.rs 第 130 行`、`canvas.rs 第 291 行`、`interact.rs 第 186 行`、`interact.rs 第 199 行`、`nav.rs 第 11 行`、`board_page.rs 第 576 行`、`chat/preview.rs 第 209 行`。
- 原型：`board.rs` 的 `zoom`（`ZOOM` 范围）、`open`（`Kind::Sub` 分支）、`escape`、`put_back`、`panel`、`backdrop`。

**文件**：

- `crates/kb-app/src/{camera.rs, stage.rs, subboard.rs, nav.rs, crumbs.rs, board_page.rs, search.rs, board_act.rs, intents.rs, chat/preview.rs}`
- `crates/kb-app/src/canvas.rs`、`interact.rs`：只改进框和 `lod` 那几行
- 截图文件：`camera_shots.rs`、`focus_shots.rs`、`full_shots.rs`、`page_shots.rs`、`tree_shots.rs`
- `assets/theme/default.toml`（`[camera]`）

**不做**：卡的手势、打开卡（PD4b）。

**交回**：bench 段 6、7 的数；截图（浮起一层、三层，浮起的板里缩放过）。

### PD4b 手势、打开、命中（Opus，PD4a 之后）

**目标**：

- **拖**：按住就拖，抬高并顺着运动方向倾斜（读弹簧速度），选中的一起走。没挪动就松手 = 单击选中。先选中才能拖、吸附、八个手柄都退役，改成四角拖。
- **连线状态**：由 `Action` 进入，点另一张卡就连，Esc 退出。
- **打开卡**：飞行弧线、背景虚化（墨色罩退役）。没打字时随鼠标倾斜，用烤好的卡面贴现场网格；打字时摆正，字由 vello 画。点外面放回。打字和"展开"照旧。
- **命中**跟着这一帧真正画出来的变换走：抬起、倾斜、浮起的那一叠（含板里的缩放）、卡页脚的"⋯"、组件里的落点。
- 删 `board_menu.rs`，操作已在 `board_act`。

**已核实的事实**：

- `interact.rs` 文件头第 1–2 行写着"先选中才能拖"。
- `canvas.rs 第 159 行` 是 `open_card`。
- `focus_view.rs`：第 24 行 墨色罩 `veil`，第 72 行 `open`，第 81 行 `close`。
- 命中表在 `kb-scene/src/board/hits.rs`：卡、页脚"⋯"、连接点、组件落点（`components::hits_at` / `drop_in`）、连线、提议框。
- 原型：`board.rs` 的 `press`、`release`、`click`、`step` 里的 `lift`、`tilt`、`open`。

**文件**：

- `crates/kb-app/src/{interact.rs, canvas.rs, focus_view.rs, board_menu.rs, board_steps.rs}`
- `crates/kb-scene/src/{snap.rs, marks.rs, ui.rs, hit.rs, board/hits.rs}`

**不做**：浮条（PD5）。

**交回**：截图（拖着、打开）；bench 段 3、4、5 的数。

### PD5 浮条、工具条、卡样式（Opus）

**目标**：

- 浮条和底部工具条换成纸条（`Prim::Sheet` + 小样 + 2–4 字名字）。
- **浮条选项合成一份**：
  - 种类、固定、衬纸、边框、颜色（同一个调色板）、标题、字号；
  - 框的形态（分区 / 子白板）和样子、线的样子；
  - 连线、围成分区、收进子白板、复制、删除、改名；
  - "⋯"放 `board_act`。
- 工具条新建框时选形态。
- **最后做的小项**：贴纸。工具条加贴纸，贴纸是一种新实例，皮肤 `sticker`，照 canvas-objects.md 的 A 路。

**已核实的事实**：

- `float_bar/mod.rs` 文件头写着两级浮条，预览走 `Ui.preview`，选项在主题 `[float_bar]`。
- 调色板在 `kb-ui widgets/palette.rs`。

**文件**：

- `crates/kb-app/src/{float_bar/*, toolbar.rs, board_act.rs}`
- `crates/kb-ui/src/widgets/*`（只改浮条、调色板的画法）
- `assets/theme/default.toml`（`[float_bar]`）、`assets/theme/paper.toml`（贴纸）

**交回**：截图（选中卡、选中框、选中线、二级展开）。

### PD6a 界面的纸：外壳（Opus，白板的包都合完以后）

**目标**：导航胶囊、聊天面板、搜索浮层、`pop_menu` 菜单、按钮、输入框底都改成 `Prim::Sheet`。高度取自 `[elev.*]`，影子来自同一盏灯；按下的按钮变矮。

**文件**：

- `crates/kb-ui/src/*`（除 `widgets/palette.rs`）
- `crates/kb-app/src/{layers.rs, paint.rs, pop_menu.rs, chat/*, search_overlay.rs}`
- `assets/theme/default.toml`（`[ui.*]`）

**交回**：截图。

### PD6b 界面的纸：各页（Sonnet，PD6a 之后）

**目标**：

- 盖层页铺在墙上，页上的块是纸：主页、设置、闪卡、日程、收集盒、阅读、个人页、目录页。
- 沉浸编辑页是浮在虚化背景前的一张纸。

**文件**：

- `crates/kb-app/src/{page_shell.rs, page_view.rs, overlays.rs, *_page/*}`
- `crates/kb-scene/src/page/*`
- `assets/theme/default.toml`（各页的 `[ui.*]`）

**交回**：截图。

### PD7 收尾（Opus）

**目标**：

- 删 paper-desk.md 第 8 节列的代码和主题段。
- 改 recursive-expand.md、space.md、restyle-v3.md、ui-redesign.md 里过期的句子，改成指向 paper-desk.md。
- 跑全套测试和 perf-gate。
- 出一套给主人看的 `--shots paper`：各缩放级、两种尺寸、打开卡、浮起三层。
- 批审一次。

## 待主人定（攒着，一起问）

- 纸桌面（[design/paper-desk.md](design/paper-desk.md) 第 9 节）：聊天栏消息用大纸还是小纸条；拖卡要不要留对齐；深色要不要做成夜里的墙；（AI 长出的子白板默认文件夹，已定）。

- 视觉重做 j 的几条已在 2026-11-26 定完，记在 [design/restyle-v3.md](design/restyle-v3.md) 第 5 节末「主人 2026-11-26 定」；只剩页边笔迹（E5）留不留纸边；留白要不要悬停预览（要重排整块白板）。样张已回答的旧问题（红色、连线笔法和两头、照片皮肤、阅读标记和翻页、紧急怎么标、远看小卡）已删。

- 画布对象（design/canvas-objects.md）：自由文字默认宋体还是手写体；框样式先做细线、粗栏线、纸签、无线四种够不够；照片和视频要不要每天发给模型看一眼写一句描述（隐私：图片会发到 Anthropic，不发就只能按说明文字和文件名找）。

- 递归展开（design/recursive-expand.md）：框在屏幕上多大就摊开（约一张卡大就摊开，还是占到屏幕一块才摊开）；层层摊开后框名每层都写还是只写外面两三层。

- 省 token（design/tokens.md）：聊天默认 Sonnet 5.5（便宜一半，推荐）还是 Opus 5.5；卡片要点只在每日整理时生成（推荐，平时不花钱）还是改卡就重写。

- 收集盒（design/inbox.md）：每日整理还要不要顺手把卡摆上白板（推荐不摆，留在收集盒自己拖）；Obsidian 原文件夹当固定分类还是只当起点（推荐起点，AI 调整要你确认）；本地认不出的手写字、照片里的字能不能发给 Claude 认（图片会离开电脑，推荐默认不发）。

- 同步（design/sync.md）：同步盘用坚果云（推荐，国内稳、手机好用；手机记的那句话被电脑收走前以明文放在坚果云）还是 Syncthing（不经服务器，但两台要同时开着、iPhone 不好用）；两台电脑改了同一段话，另一版留成草稿卡进收集盒（推荐）还是原卡里并排两版；手机是苹果还是安卓。

- 视图（design/views.md）：页面排版对齐网格自动吸附（推荐）还是像白板随便摆。

## 待办和欠账

- **直角线、目录卡三档、封面照片（主人 2026-11-25 定，见 decisions.md）**：包 elbow（线）、stack2（目录卡微缩档 + 封面照片）在做。
- **导出已做**（10a8f06）：[design/export.md](design/export.md)；kb-import `export` 模块（run / spawn / Cancel / Event / Report 同导入），`kb <库> export <目录> [--notes] [--boards]`；设置页 S3 接 `export::spawn` 待做。欠：Obsidian 认不认 `../files/` 相对链接和 group 标签位置没实开验证。
- **移植 macOS / Linux（待设计）**：wgpu 加 Metal 后端、各系统默认字体、opener / 剪贴板 / 打包逐个验；先做到 Mac 上能编译，真机验证等有 Mac。手机端另议，全部做完后主人定。
审查（[review/2026-11-24-p1p2.md](review/2026-11-24-p1p2.md)）里暂缓的项：

- 条 28（快照按区域分块）：P8 包 ① 量过一万节点，缓存重建帧约 35–40 ms，暂不做。条 29（样式合并缓存）、条 31（连线端点）已在 P8 包 ① 做。

P1、P2 结果里记下的与方案的出入，尚未做：

- 文件监听和增量索引已做（ddf3257）。收编无 id 的笔记、悬空双链即时连上也已做（1eb7b4b）。剩下：Obsidian 实际的保存、改名事件序列还没实测。
- 渐变填充（P4 和毛玻璃一起）。

第五批审查（[review/2026-11-24-batch5.md](review/2026-11-24-batch5.md)）暂缓的：

- 条 8：回放缓存按条数限，笔迹很多时改按字节限。条 18：语义笔迹每帧重建（成员查找已改成查表，P8 包 ①），假数据没有笔迹、没量。

第六批审查（[review/2026-11-24-batch6.md](review/2026-11-24-batch6.md)）暂缓的：

- 条 1、2：卡顿门槛没过，尖峰在全景平移（一万个实例全走完整路径，P50 约 20 ms）；`at` 表每帧给全部实例算一遍。
- 条 3 后半：标题自动链接的自动机在标题变了时仍在界面线程上重建，挪到 `background.rs`。
- 条 5：强杀后留下的 `*.md.tmp` 没人清。条 8：frontmatter `aliases` 的 YAML 多行列表读不出来。条 9：`draw` 的画笔名在命令说明里写死一份，不认识的画笔名静默当 pen。
- 条 12：fiber / noise / lines 底纹和 `misregister` 只剩退役风格在用，等 sketch 风格定了再决定删不删。条 15：笔迹手写字的字重、行高、偏移是字面量，收进主题 `[stroke]`。

P6、P7 留下的：

- P6 包 ② `relation_board`：真窗口里点节点聚焦没实测。
- 关窗口时正在补算的向量拿着命令层的强引用，进程退出时被硬杀（写入走操作日志，下次打开恢复）。整理已加取消。

P4 后端留下的：

- 命令 schema 已改成命令自己声明的 JSON Schema（ba62e56），CLI 不写命令时按它出帮助。

实验室和 Rust 的主题字段已经同步（一份 `assets/theme/default.toml`，风格在 `assets/theme/styles/`，见 [design/visual.md](design/visual.md) 5.1）。地图层级的 `[map]`、`[map.label.<层级>]` 也已同步（c203c42，实验室 `lab/archive/old-canvas/map.js` 同一个算法）。线条颗粒在干净线条（passes ≤ 1 且无抖动）时 Rust 不画。

- batch.rs 的 merge 仍有 `unreachable!`：新加 Change 种类要手补分支；可在 kb-domain 加 `Change::fold` 做穷举（bmerge 留下）。
- nest.rs 两处读"快照 + 未落盘改动"的叠加视图，各自重复 Contains + Confirmed 条件；可在 Relation 上加一个谓词合并（包 12 留下）。

- 包 15 留下：只剩默认值的死数据（`Global.misregister`、`TapeStyle`、FillMode 的 Hatch/Dots/Grain、`TextureKind::Lines`）要碰 board.rs、kb-render、kb-ui paint.rs，并进 restyle R2/R3 删；lab 还读的 `r_card`、`r_l`、`w_hair`、`w_bold` 等 lab 跟定稿时删；restyle-build.md 的 token 对照表里 `code_bg`、`r_s`、`r_pill`、`font_note` 已删，R1 施工时对一下；visual.md 里"七种风格"的说法、space-build.md 提到的 styles/ 已过时。
- 省 token 欠账（T1/T2）：1 小时缓存档时 `[usage] write_rate` 要手动改 2.0；出错/取消的请求不记用量。
- R4 欠账：张数和手写名字基线差几像素（measure 要加字体上沿 / 下沿度量）；背纸露得窄且淡；样张纸叠顶上满宽粗墨横线没做；条目行高 2.6 vs 样张 2.4；R3 给 draw::Text 加 stroke 后 frame.rs、edge.rs 构造 Text 处要补；`--p6-shots` 的 edges-default 是空白图，没查。
- R5 待看：R3 合入后小样标题是否仍偏灰；仍灰就在 miniature.rs 给标题加粗保底一像素。
- R7 欠账：V9c 在远景 / 铺满画面上有启发式误报（亮 1.8–2.0）；「每张卡至多一处红」要 paper-shots 输出卡片矩形才能判。

- 用户自己的 theme.toml 若还写着已删的键（tape、doodle、tag_dot、misregister、fill_mode = "hatch" 等），因为 `deny_unknown_fields` 整份加载失败、退回上一份；演示库没有这种文件。以后有真用户主题时，加载失败要在界面上说哪一行（批审 2026-11-25）。

- organize_split 的用量断言偏弱（没证明第二步记成 hard）。
- AI 调 `style` 不带 `pad` 会把框留白清回标准（整份覆盖语义）；若 AI 误用，再改成"不填不改"。展开框截图在 1280 宽时上沿被切一点。
- fake_organize 读材料格式依赖 model_text 排法，改排法要同步改。
- 空着保存的自由文字留在白板上看不见；新建自由文字先用皮肤默认大小，第一次保存再写 `size`。
- 自由文字远看现在画淡墨条，设计写不画（RX1 之后的远看路径要改，textfix 包处理）。

- 主题热载（欠账，开发时才有，不挡）：开着的程序会热载工作目录里的主题，主题加新键、旧程序在跑时控制台刷"主题有错"。

## 第一版不做

多人协作、3D、动态插件 ABI、移动端和 Web、多家会员登录、历史快照检查点、第二个模型接入。扩展点已经留好，做的时候不改核心。
