[**⬇ 下载最新版 · Windows x64 便携版（v1.4.24）**](https://github.com/hutaomianbao-ship-it/LumaView/releases/download/v1.4.24/LumaView-1.4.24-windows-x64.zip)　·　[更新说明与校验文件](https://github.com/hutaomianbao-ship-it/LumaView/releases/latest)　·　[历史版本](https://github.com/hutaomianbao-ship-it/LumaView/releases)

# LumaView · 映格

用 Rust 编写的 Windows 文件查看器。双击即可看图、播放视频和音乐，或阅读、编辑文本。工具栏在鼠标靠近时出现，移开后自动收起。

**快速开始**　适用于 Windows 10 / 11 x64。完整解压 ZIP，保留同目录下的 `libmpv-2.dll`，运行 `LumaView.exe`。把文件或文件夹拖入窗口即可浏览。

## 更多应用

打开文件，右键选择 **更多应用**。微信输入法隔空传送、小米互传、压缩工具和网盘等操作按系统菜单顺序排列。可用项目取决于文件类型和已安装的软件。要处理整个文件夹，请选「所在文件夹 · 更多应用」。

在 **更多应用 → 右键菜单设置** 中点选一项，可将它放到最外层、只在「更多应用」里显示，或隐藏它。文件和文件夹分别设置，更新后保留原来的选择。

| 更多应用 | 右键菜单设置 | 选择显示位置 |
| :--- | :--- | :--- |
| ![系统提供的文件操作](docs/screenshots/more-apps.png) | ![文件操作与显示位置](docs/screenshots/menu-settings.png) | ![将微信隔空传送置顶的示例](docs/screenshots/menu-placement.png) |

本地文件显示后，LumaView 会在独立辅助进程中预读菜单。快速切换时会跳过尚未开始的旧任务。第一次打开菜单时，如果系统扩展还没准备好，会短暂显示加载提示。传送和上传需要手动选择对应操作。

## 桌面壁纸

右键图片，选择「设置为桌面壁纸」。右键视频，可以选择「将当前帧设为壁纸」保存静态画面，也可以选择「设为动态壁纸」循环播放。关闭查看窗口后，动态壁纸仍会播放。右键选择「停止动态壁纸」可恢复原桌面。

要换一段视频，右键新视频，选择「替换当前动态壁纸」。

## 托盘与开机自启

右键系统托盘中的 LumaView 图标，即可打开深色圆角菜单。鼠标移出菜单约半秒后，菜单会自动收起。移回菜单或拖动滑条时，它会保持打开。

<img src="docs/screenshots/tray.png" alt="深色托盘菜单，壁纸音量滑条位于 51%" width="232">

**壁纸音量**默认静音，与普通视频和音乐分开控制。拖动滑条可在 0%～100% 之间实时调节，松手后保存。用滚轮或左右方向键可每次微调 1%。点击扬声器可以静音，再次点击恢复音量。切换壁纸或重新登录后仍保留设置。

重复打开文件会复用同一个窗口。点 × 后，普通播放暂停，窗口隐藏到系统托盘。左键点击托盘图标重新打开，右键选择「退出 LumaView」彻底退出。

右键托盘图标，勾选「开机自启」，登录 Windows 后即可在后台恢复上次启用的动态壁纸。请保留原视频和程序路径。选择「停止动态壁纸」会清除自动恢复记录。更新便携版前，请先从托盘退出。

## 界面预览

[深色模式](#深色模式) · [日间模式](#日间模式)　｜　点击截图可查看大图。

### 深色模式

| 图片 · 原图缩放与局部导航 | 视频 · 倍速播放与画面填充 |
| :--- | :--- |
| [![放大至 100% 的图片，左上角显示当前位置](docs/screenshots/photo.png)](docs/screenshots/photo.png) | [![视频播放界面与悬浮进度条](docs/screenshots/video.png)](docs/screenshots/video.png) |
| **音乐 · 专辑封面与播放控制** | **文本 · Markdown 阅读与编辑** |
| [![音乐播放界面与曲目信息](docs/screenshots/music.png)](docs/screenshots/music.png) | [![ Markdown 预览和编辑按钮](docs/screenshots/text-dark.png)](docs/screenshots/text-dark.png) |

### 日间模式

| 图片 · 原图缩放与局部导航 | 视频 · 倍速播放与画面填充 |
| :--- | :--- |
| [![放大至 100% 的图片，左上角显示当前位置](docs/screenshots/photo-light.png)](docs/screenshots/photo-light.png) | [![视频播放界面与悬浮进度条](docs/screenshots/video-light.png)](docs/screenshots/video-light.png) |
| **音乐 · 专辑封面与播放控制** | **文本 · Markdown 阅读与编辑** |
| [![音乐播放界面与曲目信息](docs/screenshots/music-light.png)](docs/screenshots/music-light.png) | [![ Markdown 预览和编辑按钮](docs/screenshots/text.png)](docs/screenshots/text.png) |

以上八张查看界面截图来自 v1.4.14，使用项目内置插画和示例文件。

[看图](#看图) · [看视频](#看视频) · [听音乐](#听音乐) · [阅读与编辑文本](#阅读与编辑文本) · [快捷键](#快捷键) · [构建和验证](#构建和验证)

## 打开文件

单独打开一个文件时，先显示选中的内容，再在后台读取同目录列表。双击一首歌时只收集音乐，同样地，单独打开文档时只收集文档。图片和视频可以在同一个列表中浏览。文件夹浏览按文件名自然排序，只读取当前层级。点击标题栏的文件列表图标可在左侧展开列表。图片、视频和音乐也可按 L，文本可按 Ctrl + L。单击条目打开，使用滚轮或拖动列表内的滚动条浏览。缩略图按可见范围生成，缓存在内存中。

## 窗口与工具栏

- 默认窗口为 736 × 450 个逻辑像素，较小的桌面会按工作区缩小。可继续拖动窗口边缘，最小为 540 × 350。窗口尺寸随系统显示缩放比例变化。
- 普通窗口使用圆角。最大化和全屏时恢复直角，退出后根据窗口状态自动切换。
- 图片、动图、视频、音乐、文本和 Markdown 共用底部居中的圆角悬浮工具条。鼠标靠近底部中央的工具条区域时显示，移开约 0.55 秒后收起。切换文件时保留显隐状态，文件加载完成不会自动弹出工具条。文本工具条浮在正文上方，显隐不改变排版。音乐工具条收起时，底部的细条随播放音量起伏，暂停时回落为点线。图片和视频也可以按 Tab 唤出控件。鼠标在控件上或使用键盘选取按钮时，工具条保持可用。
- 右键打开菜单，选择“复制当前文件”可将图片、视频、音乐或文档原文件粘贴到资源管理器。文档复制的是磁盘上的版本，未保存的修改请先保存。“复制文件路径”只复制路径。文档中可单独复制选中文字。
- 右键菜单选择“纯净窗口”，或按 H，切换纯净窗口。标题栏和工具栏都会隐藏，窗口大小保持不变。鼠标在上下边缘稍停可临时唤出对应控件。再次选择该菜单项、按 H 或 Esc 可恢复。用 F11 进入全屏后退出，会回到之前的窗口模式。
- T 切换深浅主题。F1 打开快捷键提示。音乐和文本模式保留常用控件。

## 两侧切换

同一列表有多个文件时，鼠标移到内容区左侧 20% 会显示上一项箭头，移到右侧 20% 会显示下一项箭头。点圆形箭头立即切换，也可以单击所在侧的画面，程序会等待系统的双击判定时间再切换。单纯悬停不会翻页。首尾循环，切换顺序与底部工具条一致。

图片、动图、视频和音乐都支持两侧切换。中央 60% 保留原操作。拖动图片不会切换文件，双击箭头以外的图片仍可缩放，双击视频仍可全屏。打开侧栏时按剩余画面宽度计算。文本编辑区不启用此功能。

## 看图

- 按住鼠标左键移动图片，松开停在当前位置。小图、适应窗口、放大、旋转和全屏都可以拖。留在视野里的边缘方便把图片拖回来。
- 滚轮围绕指针缩放。按 `C` 或点工具栏的居中按钮可以保留倍率和方向，按 `0` 恢复默认比例并居中。默认不强行放大小图。
- 在普通窗口中，静态图片放大至超出可见区域时，左上角会短暂显示导航图。点一下可定位，按住白色方框拖动可连续浏览。将鼠标移回左上角可再次显示。由视频引擎解码的图片、动图、全屏和纯净窗口不显示导航图。
- 双击图片切换到原始大小或复位。双击视频切换全屏。

## 全屏

点击底部工具条最右侧的四角图标，按 F11，或双击视频，可进入无边框全屏。右上角的方框按钮用于窗口最大化。全屏切换直接采用目标尺寸。

- 全屏时直接显示图片、动图或视频。中央区域的移动和轻微抖动不会唤出控件。
- 移到顶部或底部中央的工具条区域，在同一位置停留约 0.36 秒，分别显示标题栏或底部工具栏。鼠标停在底部工具条上时，工具条保持显示，可连续点击上一个或下一个。移开约 0.55 秒，工具条自动收起。拖动图片或进度条时不会误触发。
- 也可用 Tab 键调出控件。打开快捷键面板、文件列表或使用键盘选取按钮时，控件会保留，方便操作。
- Esc 先关闭面板，再退出全屏。F11 直接切换全屏状态。退出后恢复之前的窗口大小或最大化状态。
- 按 `T` 切换深浅主题。初始为深色，主题、音量和速度在本次运行期间保留。浏览、旋转和移动均不会改写原始文件。

## 看视频

### 字幕

在底部悬浮栏点击 **字幕**。菜单会显示当前字幕来源，两个开关默认开启，切换视频和重启软件后都会保留设置。

| 深色模式 · 仅保留内嵌字幕 | 日间模式 · 自动加载外挂字幕 |
| :--- | :--- |
| ![深色字幕菜单，外挂字幕已关闭](docs/screenshots/subtitles-dark.png) | ![日间字幕菜单，外挂字幕已开启](docs/screenshots/subtitles-light.png) |

- 按 **S** 显示或隐藏字幕。已经压进视频画面的文字无法隐藏。
- 按 **Shift + S** 切换是否自动加载同目录的外挂字幕。比如播放 `电影.mkv` 时，可以匹配 `电影.srt`、`电影.zh-CN.srt` 等文件。关闭后会立即卸载外挂字幕，有内嵌字幕时会切回内嵌字幕。重新开启会立即查找匹配文件，播放位置和暂停状态保持不变。

底部悬浮栏或字幕菜单展开时，普通底部字幕会上移，收起后恢复原位。

### 播放控制

- 点击倍速右边的 **原比例 / 填充** 按钮，或按 **V**，切换画面显示方式。按钮显示当前状态。默认按原始比例显示完整视频。填充时按原比例居中放大，自动裁掉超出窗口的边缘。窗口尺寸改变、全屏或打开文件列表时，画面会随可用空间调整。此设置仅在本次运行中保留，不修改源文件。
- 短按 `←` / `→` 快退或快进 5 秒，持续按住约 0.28 秒后开始 3× 回看或快进。松开按键或切到其他窗口时，恢复原先的速度和播放或暂停状态。
- 向右使用播放器的 3× 播放。向左按时间逐步回退并静音，关键帧间隔长或解码较慢的片源可能有跳帧。
- 单击画面或按空格暂停、继续播放。支持拖动进度和音量、静音及单个循环。
- 点击倍速按钮打开竖排菜单，从上到下为 **2×、1.5×、1.0×、0.75×、0.5×**。1.0× 固定在中间，正常情况下正对原按钮。靠近屏幕边缘时自动避开任务栏。勾号表示当前速度，点击一档立即应用。
- 也可在菜单中用 ↑ / ↓ 或滚轮选择，Enter 确认，1 恢复原速。点击菜单外或按 Esc 可取消。长按左右键仍然是临时 3×，松开恢复选定的速度。

## 听音乐

可打开 MP3、WAV、FLAC、M4A、AAC、OGG、Opus、WMA、APE、AIFF、ALAC 等音频文件。会尝试读取内嵌封面、艺术家、专辑、采样率与位深或码率。没有封面时会查找同目录的 cover.jpg、cover.png、folder.jpg 和 front.jpg，找不到则显示唱片。

默认按列表顺序播放到末尾。点击循环按钮可启用单曲循环。播放、暂停、长按方向键、音量和进度控制与视频一致。按 L 展开队列，按 PgUp 和 PgDn 切歌。媒体内容在本机播放。

## 阅读与编辑文本

支持 C / C++、C#、HTML、CSS、JSON、JavaScript、TypeScript、Python、Rust、Java、SQL 等源码的查看和编辑。按文本打开，不执行脚本。代码使用等宽字体，简单区分注释、关键字、字符串、名称和数字。输入暂停 220 毫秒后刷新。为保证响应速度，超过 512 Ki 个 UTF-16 单元或 6000 个着色片段时使用单色显示。TS 文件打开时会检测视频流特征。

支持 .plist（不区分大小写）。XML 和纯文本可直接编辑。二进制 bplist00 以只读 XML 预览，UID 显示为 UID(编号)，右键复制当前文件仍复制原文件。文件和展开后的预览分别限制在 32 MiB 以内。

- 可以直接打开 TXT、MD、Markdown、LOG、RST、INI、CFG、CSV、SRT、LRC、JSON、XML、YAML 等文本。仅编辑文字内容。按 Ctrl + N 新建文档。按 Ctrl + L 浏览同目录的文档。
- 自动识别带或不带 BOM 的 UTF-8、UTF-16、UTF-32，尝试识别 GBK、GB18030、Big5、Shift_JIS 和其他常见旧编码。没有编码标记的短文本可能有多种有效解读。如遇乱码，点击悬浮条上的编码或按 Ctrl + E 重新选择。
- Markdown 默认先预览，点击“编辑”或按 Ctrl + M 返回原文。预览支持标题、强调、列表、引用、代码与基础表格。链接与图片只显示文字，不连接外部资源。超过 2 MB 的 Markdown 直接显示源文本。单个文本文件最大为 32 MB。
- 保存选项、编码菜单、另存为、替换确认和未保存提示跟随应用的深浅主题。另存为默认使用当前文件夹，新建文档默认使用系统文档目录。“浏览…”可打开 Windows 文件选择器，按系统主题显示。
- Ctrl + S 保存，Ctrl + Shift + S 另存。普通保存保留编码、BOM 和换行风格。需要转换时点击“保存”右侧箭头，选“另存为 UTF-8”。无法完整解码、出现无法写入的字符，或者原文件已被其他程序改动时会阻止直接覆盖。离开有修改的文档时可选择保存、放弃或取消。
- Ctrl + 加号或减号调整字号，Ctrl + 0 恢复。文本编辑区保留原生选择、复制、粘贴和撤销操作。

## Windows 默认应用

解压便携包不会自行修改文件关联。已注册的安装版可点击首页左上角的齿轮图标，也可在 Windows 设置 → 应用 → 默认应用 → 映格 LumaView 中管理。移动程序以后，旧的路径将会失效。按需要在设置中选择其他应用即可更换默认程序。

源码中的 scripts/associations.ps1 默认只检查当前用户的文件关联。Register 模式添加“打开方式”和默认应用页面，Apply 还会设置当前用户的文件类型后备关联。原关联记录保存在安装目录 previous-associations.json。RestoreFallbacks 只对仍指向映格的后备关联恢复旧值。Windows 设置中的用户选择优先，脚本不会改写受保护的用户选择。

## 快捷键

| 操作 | 按键 |
| --- | --- |
| 打开文件 / 文件夹 | Ctrl + O / Ctrl + Shift + O |
| 上一个 / 下一个文件 | PgUp / PgDn，或 Ctrl + ← / → |
| 图片翻页 | ← / → |
| 图片缩放 | 滚轮，+ / −，或 ↑ / ↓ |
| 居中 / 默认比例并居中 / 原始大小 | C / 0 / 1 |
| 顺时针旋转 90° | R |
| 视频、音乐或动图播放 / 暂停 | 空格 |
| 视频与音乐后退 / 前进 5 秒 | 短按 ← / → |
| 视频与音乐 3× 回看 / 快进 | 长按 ← / → |
| 视频与音乐音量 / 静音 | ↑ / ↓ 或滚轮，M |
| 显示或隐藏字幕 | S |
| 自动加载外挂字幕 | Shift + S |
| 缩略图 / 快捷键 | L / F1 |
| 切换深浅主题 | T |
| 切换控件 / 激活 | Tab 或 Shift + Tab / Enter 或空格 |
| 纯净窗口 | 右键菜单选择“纯净窗口”，或按 H |
| 全屏 / 返回 | F11 / Esc |

## 格式与性能

图片由 Windows 图像组件（WIC）、resvg 和随包提供的 libmpv 共同处理。常见格式包括 JPEG、PNG、WebP、GIF、APNG、BMP、TIFF、AVIF、HEIC、JPEG 2000、JPEG XL、EXR、QOI、SVG。相机 RAW 和部分容器变体取决于电脑上的解码器。静态 SVG 在本地渲染，不加载外部资源。

视频使用 libmpv，常见容器包括 MP4、MKV、WebM、MOV、AVI、FLV、WMV、TS，编码包括 H.264、HEVC、VP9、AV1。容器扩展名不能保证每种编码都可播放。打开视频时先尝试显示首帧预览，播放器就绪后开始播放。预览与实际开始播放是两个不同时间点。

窗口使用 Direct2D 和 DirectWrite。普通静态图片无需先初始化视频引擎，邻近图片在后台预读。为控制内存，大图可能按尺寸和像素上限缩小解码。显示的原始尺寸来自源文件。

打包后可运行 `./scripts/install.ps1` 部署到 `%LOCALAPPDATA%\Programs\LumaView`，可选参数 `-Folder` 指定其他位置，`-SetDefaults` 同时设置当前用户的后备关联。可使用 ./scripts/associations.ps1 -Mode Apply -Groups Code,Text,Music 仅设置代码、文本和音乐的后备关联，不修改网页协议。

## 构建和验证

需要 Windows x64、Rust stable 的 MSVC 工具链、Visual Studio C++ 生成工具与 Windows SDK。素材均已内置，无需安装 Node.js。

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
.\scripts\package.ps1
```

打包脚本运行测试、构建发布版，在 `dist` 下生成便携包、源码包及校验文件。先查找 `runtime/libmpv-2.dll`，也能使用与源码目录平级的同版本便携包中的 DLL；缺少时从指定的 GitHub 发布包下载并核对 SHA-256。依赖已缓存时可执行 `.\scripts\package.ps1 -Offline`。仅运行 `cargo build --release --locked` 时，请自行把 DLL 放在生成的 EXE 旁边。

可选的窗口测试使用 Python 3.10 以上版本的标准库，在本机桌面上运行，仅控制测试启动的窗口。可追加 `--video "视频路径"`，使用时长至少 25 秒且可定位的本地视频验证播放控制。

```powershell
python scripts/smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe
python scripts/dialog_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe
python scripts/doc_music_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe
python scripts/dock_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe --video "本地测试视频.mp4"
python scripts/compact_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe
python scripts/layout_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe --video "本地测试视频.mp4"
python scripts/context_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe "本地测试视频.mp4"
python scripts/side_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe --video "本地测试视频.mp4"
python scripts/fullscreen_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe --video "本地测试视频.mp4"
python scripts/speed_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe "本地测试视频.mp4"
# 以下测试还需要 FFmpeg，用于生成临时视频，检查显示比例、悬浮条及字幕切换。
python scripts/fill_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe
python scripts/subtitles_smoke.py dist/LumaView-1.4.24-windows-x64/LumaView.exe
```

UI 的间距、控件分组和键盘焦点参考 [WinUI Gallery](https://github.com/microsoft/WinUI-Gallery) 与 [Fluent 2 工具栏使用指南](https://fluent2.microsoft.design/components/web/react/core/toolbar/usage)。图片导航和视频控件的交互参考了[果核看图](https://pic.ghxi.com/zh/docs/viewing)和 [IINA](https://iina.io/)。首页插画由项目内的 scripts/art.cjs 绘制。项目许可为 GPL-3.0-or-later，见 `LICENSE`。依赖说明见 `THIRD-PARTY-NOTICES.txt` 和 `RUST-LICENSES.txt`。
