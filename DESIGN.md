# Pumice 设计规范

Pumice 是终端应用：界面只有「标签条 + 终端」两层，其余交给用户的程序。设计目标是让这层外壳安静、精确、不抢内容，并在浅色/深色下都成立。

## 设计标准

- **技术栈分层**：`nsh/base` 提供行为（角色、按压、焦点、键盘、无障碍），`src/ui/` 是 Pumice 自己的样式层，`src/app.rs` 只组合 `ui` 组件与布局。
- **颜色只来自 token**：界面代码（`src/app.rs`、`src/ui/`）不出现十六进制/RGB/调色板类名。语义 token 定义在 `theme.json`（shadcn `cssVars` 格式，浅色与深色两套）：
  - `background` / `foreground`：终端页面的底与字
  - `card` / `border`：标签条与分隔线
  - `muted-foreground`：未选中的标签、图标
  - `accent`：hover 的一层淡背
  - `radius`：圆角（0.5rem），标签、图标按钮共用
- **字体**：界面文字 13pt（标签），终端默认 13pt / 行高 18pt，可在配置里改。界面与终端都只用等宽字体族（`font-mono`，可由配置覆盖）；不引入第二种字号做层级，层级靠颜色（前景/次前景）与背景。
- **间距**：4pt 的倍数。标签条高 38pt、内边距 8pt、标签间距 4pt、标签内左右 10/4pt；标签与图标按钮共用同一圆角。
- **图标**：Lucide 几何，单一描边（2），作为 SVG 绘制并由 token 着色（`ui/icon.rs`），不使用字符或 emoji 当图标。
- **状态**：hover 是 `accent` 的淡背（比 selected 弱）；selected 用 `background` + `foreground`（标签与页面连成一块）；pressed 在 hover 基础上略降透明度；关闭按钮与新建按钮的尺寸固定，不因状态改变布局。
- **目标平台**：桌面优先（键盘 + 指针，紧凑密度）。移动端需要 44pt 触控目标与不同的标签呈现，不在当前范围。

## 组件（`src/ui/`）

| 组件 | 基于 | 变体/尺寸 | 状态 |
| --- | --- | --- | --- |
| `Icon` | `image` + `ImageSrc::svg_markup` | 12 / 14 / 16pt；可指定 token 着色 | — |
| `IconButton` | `nsh/base` `button` | 20（标签内）/ 28（标签条）/ 32（工具栏） | hover、pressed、disabled（来自基础件）、focus |
| `terminal_tab` | `nsh/base` `tab` | 固定高度 28pt | selected、hover、focus-visible（标签列表 roving 焦点） |

`IconButton` 必须带 `accessibility_label`（图标本身没有文字）；标签由 `Tab` 提供 `role=tab` 与 selected 语义。

## 动效 token（`src/ui/motion.rs`）

| Token | 值 | 用途 |
| --- | --- | --- |
| `INSTANT` | 150ms, ease-out | hover 淡背、选中标签的底色与字色切换 |
| `FAST` | 200ms, ease-out | 控件状态变化（当前仅标签的过渡使用 `INSTANT`，`FAST` 留给后续工具栏） |

减少动效（`reduce_motion()`）时，颜色的过渡变为瞬时；标签列表的 roving 焦点本身没有动画。

## 动效清单（本屏：单窗口 + 标签条 + 终端）

| 变化 | 工具 | token | 减少动效时 |
| --- | --- | --- | --- |
| 指针悬停标签 / 图标按钮 | 颜色过渡 | `INSTANT` | 瞬时 |
| 按下图标按钮 | 底色 + 透明度（`active`） | `INSTANT` | 瞬时（状态仍可见） |
| 选中标签移动 | 标签底色与字色过渡（无滑动指示条） | `INSTANT` | 瞬时 |
| 新标签出现 | 无 | — | — |
| 标签关闭 | 无 | — | — |
| 标题变化 | 无（文本直接更新） | — | — |
| 终端内容刷新 | 无（内容本身是连续变化的，任何动画都会拖慢阅读） | — | — |
| 光标 | 静态方块（不闪烁） | — | — |

理由：终端应用的动效预算应该几乎为零——它服务于连续阅读，任何过渡都不能延迟字符出现。标签选中是唯一「位置/状态变化」的地方，用一次颜色过渡表达从属关系即可；新标签由用户刚按下的按钮在原位产生，动画反而增加等待。

## 键盘与无障碍

- `Cmd+T` 新建、`Cmd+W` 关闭、`Cmd+1–9` 切换、`Ctrl+Tab` / `Ctrl+Shift+Tab` 循环。
- 标签条是 roving focus：Tab 进入当前标签，方向键 / Home / End 在标签间移动并即时切换，Space/Return 按压——由 `nsh/base` 的 `Tabs` 实现。
- 每个标签可被屏幕阅读器读出名称与 selected 状态；关闭按钮与新建按钮有可读名称；终端的无障碍名称是 "Terminal"。
- 焦点可见性由平台与基础件提供；终端获得焦点时键盘输入直接进入 PTY。

## 完成检查（当前状态）

| 组 | 结果 |
| --- | --- |
| 圆角 | 通过：全部来自 `theme().radius`（0.5rem），标签与图标按钮一致；无一次性数值 |
| 字体与层级 | 通过：13pt 标签、13pt 终端（可配置），层级用前景/次前景而非字号 |
| 间距与对齐 | 通过：4pt 的步进；标签条内容共用 8pt 左右内边距；标签内两段间距 8pt（标题与关闭按钮） |
| 颜色与表面 | 通过：仅 token；浅/深两套定义在 `theme.json` |
| hover / pressed / selected | 通过（行为与样式在代码中；见下「未验证」） |
| `ui` 层 | 通过：`app.rs` 只用 `ui` 组件与布局原语，未直接给基础控件上样式 |
| 动效 | 通过：清单如上，token 在 `ui/motion.rs` |
| 无障碍与键盘 | 通过：role/label/selected 均来自基础件；快捷键有 Rust 测试覆盖 |
| 平台 | 桌面 | 通过；移动端不在范围 |

**未验证（环境限制）**：本环境没有屏幕录制/截图权限（`screencapture` 返回 “could not create image from display”），因此浅色/深色截图、hover 与 pressed 的实际像素表现、不同字号下的换行与对齐未能人工目视核对。行为层由无窗口测试覆盖：应用能挂载终端、标签数量随快捷键变化、PTY 输出能到达终端文本。合并前应在真机窗口里按上表逐组目视复核一次。
