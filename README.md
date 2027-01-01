# 东方素材提取器（thunpack）

面向东方 Project 正作弹幕作品（TH06–TH20）的「一键解包」工具：选好游戏目录，一次得到图片、文本、脚本、BGM 等素材，适合素材整理、文本查阅、wiki 编辑等用途（另附实验性的对话 wikitext 导出）。

- **单文件可执行**：Rust 编写，内置 thtk，不依赖 Python / pixi / PowerShell。
- **本地 Web 界面**：双击即用，自动打开浏览器；也可纯命令行调用。
- **只读解包**：专注把游戏资源拆出来，不包含重打包功能；需要改写或回封资源请使用 thtk、thdat-nc 等工具。
- **输出集中管理**：默认输出到程序目录下的 `output/`，每次运行前只清空其中 6 个生成子目录，不碰其他文件。

> 旧版 Python + pixi 脚本已归档；可用 git 标签 `backup/pre-rust-refactor` 查看，对应旧版 Release 仅作留档，不再维护。

## 下载

- 新版（Windows x64）：到 [GitHub Releases](https://github.com/VincentDirac/thunpack/releases) 下载 `thunpack-v<版本>-win64.zip`，解压后双击 `thunpack.exe`，或把游戏文件夹拖到 `一键解包.bat` 上。
- 旧版 Python 脚本：在同一 Releases 页面查看「Python 旧版（归档）」。
- 压缩包内已附带 `README.md`、`LICENSE` 与 `thtk` 的许可文件，无需另外安装 Python 或 thtk。

## 快速开始

### 拖拽一键解包（最省事）

- 把游戏文件夹（含 `thXX.exe`）拖到 `一键解包.bat` 上，松手即自动解包；`dist\` 里也附带了一份同名批处理，可和 exe 一起拷走使用。
- 也可以把游戏文件夹直接拖到 `thunpack.exe` 上，效果等同于 `unpack <游戏目录>`。
- 双击 `一键解包.bat`（不带文件夹）则启动图形界面。

### 图形界面（推荐）

1. 运行 `thunpack.exe`（构建后位于 `dist/thunpack.exe`）。
2. 浏览器会自动打开本地页面；选择游戏目录（包含 `thXX.exe` 的文件夹），页面会显示识别出的作品与版本。
3. 需要的话修改输出位置、勾选步骤或 BGM 选项，点击「开始一键解包」。
4. 完成后可一键打开输出文件夹，查看 `dialogue/`、`bgm/`、`anm/` 等。

界面里还能管理最近使用的游戏目录、仅清空输出、复制运行日志、自定义 thtk / ffmpeg 路径。关闭页面后进程仍在后台时，可点页脚的「退出程序」。

```powershell
thunpack.exe                    # 默认启动 GUI 并自动打开浏览器
thunpack.exe gui --no-open      # 只启动服务，不打开浏览器
thunpack.exe gui --port 8765    # 固定端口（默认随机空闲端口）
```

### 命令行

```powershell
# 基础解包（输出到程序目录/output，先清空旧的生成子目录）
thunpack.exe unpack "D:\Touhou\th20"

# 指定输出目录，且不清理旧文件
thunpack.exe unpack "D:\Touhou\th20" --out "D:\out\th20" --no-clean

# BGM 同时转 MP3、循环 2 遍、淡出 2 秒、320kbps
thunpack.exe unpack "D:\Touhou\th12" --mp3 --fade 2 --loops 2 --bitrate 320k

# 只想要部分步骤
thunpack.exe unpack "D:\Touhou\th19" --no-dat --no-ecl --no-bgm

# 把本次参数写回配置文件（含输出目录、步骤开关、BGM 参数等）
thunpack.exe unpack "D:\Touhou\th20" --out "D:\out\th20" --save-config

# 检测游戏（输出 JSON）
thunpack.exe detect "D:\Touhou\th20"

# 清空输出目录中的生成内容
thunpack.exe clean --out "D:\out\th20" --game-dir "D:\Touhou\th20"

# 查看配置路径与当前配置
thunpack.exe config
```

`unpack` 的步骤开关：`--no-clean`、`--no-dat`、`--no-anm`、`--no-msg`、`--no-ecl`、`--no-encoding`、`--no-bgm`、`--no-dialogue`。其他参数：`--fade <秒>`、`--loops <次数>`、`--bitrate <码率>`、`--tools-dir <目录>`、`--ffmpeg <路径>`。

### 从源码构建

需要 Rust 稳定版工具链（edition 2024）。

```powershell
cargo test
cargo build --release --locked
copy target\release\thunpack.exe dist\thunpack.exe
copy 一键解包.bat dist\一键解包.bat
```

- 运行环境：Windows 10/11 x64，无其他运行时依赖。
- 仅转 MP3 时需要 `ffmpeg`（在 PATH 中或通过配置 / 界面指定；程序会自动在 PATH 中查找）。

## 解包流程与输出

固定顺序：`prepare → dat → anm → msg → ecl → encoding → bgm → dialogue`。

| 步骤 | 做什么 | 产物（位于输出根目录下） |
| --- | --- | --- |
| 准备 | 校验输出目录并清空 6 个生成子目录 | `data/ anm/ msg/ ecl/ bgm/ dialogue/` |
| DAT | `thdat -x` 解包 `thXX.dat` | `data/` 原始文件（TH06 支持多包/单包/PKGL；无数据包时才回退散装模式） |
| ANM | `thanm -x` 解包 `.anm` 为 PNG 等 | `anm/<类型>/…` 与 `anm/anm.txt` 列表汇总 |
| MSG | `thmsg -d` 解包对话 / 符卡 / 结局文本 | `msg/` |
| ECL | `thecl -d -rxj` 反编译弹幕脚本 | `ecl/` |
| 编码 | 把 `data/`、`msg/` 下文本类输出从 Shift-JIS 转为 UTF-8 | 原地覆盖 |
| BGM | 解析 `thbgm.fmt`，从 `thbgm.dat` 切出 WAV 并生成曲目表 | `bgm/*.wav`、`BgmForAll.ini`、`BgmForAll+.ini`、`BgmList.txt`；`--mp3` 时另生成 `bgm/mp3/` |
| 对话（实验性） | 从 `msg/*.txt` 提取基础对话，生成简单 wikitext | `dialogue/*.txt` |

细节：

- **BGM**：`loops = 2` 表示原曲 + 一遍循环后接淡出；`fade` 为淡出秒数（0～30，默认 3）；`BgmForAll.ini` 的 `PATH` 指向原游戏的 `thbgm.dat`，不会复制整个数据包。曲名从 `musiccmt.txt` 解析并写入 `BgmForAll+.ini` 与 `BgmList.txt`。
- **对话 wikitext（实验性）**：目前只做了基础解析，支持常见的自机/敌机对话、BGM 切换标记，并跳过 staff / vs / end / output 类文本；多种旧式或特殊文本格式尚未解析。
- **编码**：用 `encoding_rs` 自动判断是否已是合法 UTF-8，不是则按 Shift-JIS 解码后写回，不再需要 chardet。
- **thtk 来源**：优先使用配置里的工具目录 → 程序目录下的 `thtk/` → 可执行文件内置的 thtk（首次使用时释放到 `%LOCALAPPDATA%\thunpack\tools`）。`thtk/` 仅在构建时参与打包。
- **TH06 数据包**：识别 `th06_*.DAT` / `th06c_*.DAT` 集合、同名单包（如 `th06.dat`），以及 `data/th06*.dat` 形式的 PKGL 归档。PBG3 归档用内置 `thdat` 逐个解包；PKGL 归档需要自备 `thdat-nc`（`thdat-nc.exe` / `thdat-nc-win.exe`，放在程序目录、thtk 工具目录或 `PATH` 中即可自动识别）。
- **安全校验**：拒绝把磁盘根目录、程序所在目录、游戏目录或其父目录作为输出目录；清空只影响输出根目录下的 6 个生成子目录。

## 支持作品

- 支持 thtk 版本表中的东方正作弹幕作品（TH06～TH20，含 `thXXtr.exe` 体验版）；格斗作（如 th145、th155）不支持。
- 已实测：TH06～TH13、TH15、TH17、TH18、TH19、TH20（含 TH20 体验版）。其余版本理论支持，未逐一实测。
- TH06 会优先识别并解包 DAT 归档集合（`th06_*.DAT`、`th06c_*.DAT`）、单包（`th06.dat` 等）或 `data/th06*.dat` PKGL 归档；只有都没找到时才回退读取游戏目录中的散装文件。TH06 的 BGM 为独立 WAV，仍会跳过 BGM 抽取。
- PKGL 归档（如红魔乡新典）需要 `thdat-nc` 作为 TH06 后端；缺少时 `dat` 步骤会明确报错并提示放置位置。容器解出的后续 ANM（DDS 贴图）等仍沿用 thtk 流程，未做专门适配。
- 个别文件解包失败会记为警告并继续流程，不会让整次运行失败；若 thtk 本身报错，请向 thtk 项目反馈。

## 配置

配置文件是 TOML，路径按以下顺序决定：

1. 环境变量 `THUNPACK_CONFIG` 指定的路径；
2. 程序目录下的 `thunpack.toml`（便携模式，目录可写时）；
3. `%APPDATA%\thunpack\config.toml`（程序目录不可写时）。

示例（`thunpack.exe config` 可打印当前完整配置）：

```toml
game_dir = "D:\\Touhou\\th20"   # 上次选择的游戏目录
output_dir = ""                 # 留空 = 程序目录/output
tools_dir = ""                  # 留空 = 程序目录/thtk 或内置 thtk
ffmpeg_path = ""                # 留空 = 在 PATH 中查找 ffmpeg

[steps]
dat = true
anm = true
msg = true
ecl = true
encoding = true
bgm = true
dialogue = true
clean_before = true

[bgm]
loops = 2
fade = 3.0
mp3 = false
mp3_bitrate = "320k"

recent_games = ["D:\\Touhou\\th20"]
```

## 没有 ffmpeg 怎么办？

`ffmpeg` 只用于可选的「同时转 MP3」，不装也不影响其他功能：

- 关闭「同时转 MP3」（或命令行不加 `--mp3`）：BGM 仍会输出 WAV、`BgmForAll.ini`、`BgmForAll+.ini` 与 `BgmList.txt`，可直接使用。
- 勾选/加了 `--mp3` 但找不到 ffmpeg：程序不会失败，会给出警告并跳过 MP3 转换，其余步骤照常完成。图形界面会在勾选时直接提示。
- 想启用 MP3，任选一种方式：
  1. 把 `ffmpeg.exe` 放到 `thunpack.exe` 同目录（程序会自动识别）；
  2. 安装 ffmpeg 并把它加入 `PATH`；
  3. 在图形界面「高级设置 → ffmpeg.exe 路径」中选择它，或命令行传 `--ffmpeg "路径\ffmpeg.exe"`，或写进配置 `ffmpeg_path`。

## 已知限制

- **libjpeg-turbo 未整合**：随仓库内置的 thtk 尚未链接 libjpeg-turbo，个别使用 JPEG 纹理的作品在 ANM 解包时可能报错；当前按警告处理，其余步骤照常进行。实测 TH19 的 124 个 ANM 均正常解出。
- 对话 wikitext 仅为实验性基础实现，多种文本格式未解析完整，角色名、译名等仍需人工校对。
- 仅支持 Windows（依赖 thtk 的 Windows 可执行文件与系统目录打开逻辑）。
- 不支持重打包（回封 DAT/ANM 等）；本工具只做资源提取。

## 致谢

- thtk 工具集：[thpatch/thtk](https://github.com/thpatch/thtk)（许可与源码说明见 `thtk/` 内文件；`thtk/` 目录用于构建时打包，运行时无需单独安装）
- BGM 切片思路参考：[thbgm-unpack](https://gitee.com/wdsjimin/thbgm-unpack)
- 感谢 ZUN、THPatch、THBWiki 社区及所有东方工具作者
