# 自用一键式东方正作全解包

（其实就是个调包脚本）

## 环境要求

### Python
- **版本**：Python 3.10 或更高版本（兼容至 3.14）
- **依赖包**：`chardet`、`numpy`（自动从 `pyproject.toml` 安装）

### 系统工具
- **thtk**（必须）：东方正作解包工具集，可以加入 PATH 环境变量，此项目已经内置
  - 下载：https://github.com/thpatch/thtk 或 https://nightly.link/thpatch/thtk/workflows/build/master
  - 需要以下命令可用：`thdat`, `thanm`, `thmsg`, `thecl`
- **FFmpeg**（可选，仅在使用 `--mp3` 时需要）：用于将 WAV 转换为 MP3，需加入 PATH
  - 下载：https://ffmpeg.org/download.html 或 https://www.gyan.dev/ffmpeg/builds/

## 用法

### 方法 1：Python 模块方式（推荐）

使用 pixi 环境运行（自动处理依赖）：

```bash
# 基础解包
pixi run unpack D:\Touhou\th20

# 带 MP3 转换的解包（需要 FFmpeg）
pixi run unpack D:\Touhou\th20 --mp3

# 带淡出效果的解包
pixi run unpack D:\Touhou\th20 --fade

# 完整示例：MP3 + 淡出 + 清理
pixi run unpack D:\Touhou\th20 --mp3 --fade --clean
```

### 方法 2：批处理脚本（传统方式）

将游戏所在文件夹拖动到 `一键解包.bat` 上，根据提示按 `回车键` 或输入 `y`/`n`。

### 注意

游戏文件夹名最好不要带有空格或特殊字符。最好改为全英文+数字的形式以避免任何因编码而可能产生的问题。

### 清空解包文件

点击 `点击清空解包文件.bat` 可清空所有生成内容。

### 命令行选项

```bash
python -m thtk_unpack_all_in_one.cli --help
```

常用参数：
- `game_dir`：游戏目录路径（必要位置参数）
- `--mp3`：同时将 WAV 转为 MP3（需要 FFmpeg）
- `--fade <seconds>`：淡出时长，默认 3.0 秒
- `--clean`：解包前清理输出目录
- `--no-clean`：不清理输出目录（默认清理）
- `--skip-dat`：跳过 DAT 解包
- `--skip-anm`：跳过 ANM 解包
- `--skip-msg`：跳过 MSG 解包
- `--skip-ecl`：跳过 ECL 解包
- `--skip-encoding`：跳过编码转换
- `--skip-bgm`：跳过 BGM 解包
- `--skip-dialogue`：跳过对话处理

## 支持的游戏

- **已验证**：星莲船（th12）、鬼形兽（th17）、虹龙洞（th18）、兽王园（th19）、锦上京（th20）
- **理论支持**：th06～th20（东方新作弹幕作）
- **不支持**：旧作、游泳作、刚欲异闻等
- **其他说明**：可能存在 bug，欢迎反馈；若为 thtk 工具本身报错，请去 thtk 项目反馈

## 包含内容

### thtk

thtk是由西方大佬编写的一套东方正作解包工具集（不支持旧作、游泳作和刚欲异闻），项目源地址：<https://github.com/thpatch/thtk>

可自行编译，这里直接给出来自官方的nightly build，源地址：<https://nightly.link/thpatch/thtk/workflows/build/master>

解包的相关参数已预设。如果需要自定义，请直接使用thtk，并不需要此脚本。

### thbgm.py

BGM 音频提取脚本，基于 **thbgm-unpack** 修改

- 项目源地址：https://gitee.com/wdsjimin/thbgm-unpack
- **修改内容**：添加了淡出效果（`--fade` 参数），输出音频在结尾包含 3 秒淡出
- **原始功能**：支持 WAV 导出、BgmForAll.ini 生成、指定循环次数等

### shift_jis_to_utf-8.py

将文本文件中恼人的shift_jis编码转换为utf-8。纯粹从网络来的，忘记参考哪的了。一些文本编辑器在打开txt文件时会自动用适合的编码打开。

### transBFA.py

用于把BgmForAll.ini中的文件名替换成曲目名，暴力循环（

### 一键解包.bat

主要的批处理脚本。

### 点击清空解包文件.bat

为了避免拆不同游戏的内容混淆以及删旧文件删半天写的，建议拆过一部游戏后拆另一部游戏前点击此文件。

### transDialogue.py

对话文本提取脚本

- **意图**：从 `.msg` 文件提取对话内容，生成可编辑的 wikitext 格式，减少手工整理工作
- **当前状态**：功能基本可用但不完美，主要作为辅助参考

## 故障排除

### 找不到 thtk 工具

错误信息：`找不到 thdat` 或 `thdat 命令不存在`

**解决**：
1. 下载 thtk：https://github.com/thpatch/thtk
2. 解压到本地目录（如 `C:\thtk`）
3. 将该目录加入 Windows PATH 环境变量
4. 重启终端，验证 `thdat -V` 可执行

### 找不到 FFmpeg（使用 `--mp3` 时）

错误信息：`ffmpeg 命令不存在` 或 `找不到 ffmpeg`

**解决**：
1. 下载 FFmpeg：https://ffmpeg.org/download.html
2. 解压到本地目录（如 `C:\ffmpeg`）
3. 将 `bin` 目录加入 PATH（如 `C:\ffmpeg\bin`）
4. 重启终端，验证 `ffmpeg -version` 可执行

### Python 版本过低

确保 Python 版本 ≥ 3.10：

```bash
python --version
```

## 说明

纯娱乐练手内容。还有诸多可拓展和改进之处。该项目致力于为东方同人创作者提供快速、便利的素材提取工具。

## 感谢

- 感谢博丽神主 ZUN，感谢 THPatch 及 THBWiki
- 感谢 thtk 项目 https://github.com/thpatch/thtk
- 感谢 thbgm-unpack 项目 https://gitee.com/wdsjimin/thbgm-unpack
