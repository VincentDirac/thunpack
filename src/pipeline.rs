use crate::bgm;
use crate::config::Config;
use crate::encoding;
use crate::event::{Event, Level, RunReport, Stats, StepStatus, STEP_DEFS};
use crate::game::GameInfo;
use crate::tools::{self, Tools};
use crate::util::hidden_command;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub struct RunRequest<'a> {
    pub cfg: &'a Config,
    pub exe_dir: &'a Path,
    pub game: GameInfo,
    pub tools: &'a Tools,
    pub cancel: &'a AtomicBool,
}

#[derive(Clone, Debug)]
pub struct OutputLayout {
    pub workspace: PathBuf,
    pub anm: PathBuf,
    pub msg: PathBuf,
    pub ecl: PathBuf,
    pub bgm: PathBuf,
    pub dialogue: PathBuf,
}

impl OutputLayout {
    fn new(root: PathBuf) -> Self {
        Self {
            workspace: root.join("data"),
            anm: root.join("anm"),
            msg: root.join("msg"),
            ecl: root.join("ecl"),
            bgm: root.join("bgm"),
            dialogue: root.join("dialogue"),
        }
    }

    fn all_dirs(&self) -> [&PathBuf; 6] {
        [&self.workspace, &self.anm, &self.msg, &self.ecl, &self.bgm, &self.dialogue]
    }
}

/// 校验输出目录，防止误删游戏目录或磁盘根目录。返回绝对路径。
pub fn validate_output_root(cfg: &Config, exe_dir: &Path, game_dir: Option<&Path>) -> Result<PathBuf, String> {
    let raw = cfg.effective_output_dir(exe_dir);
    let root_abs = std::path::absolute(&raw).map_err(|e| format!("无法解析输出目录 {}：{e}", raw.display()))?;
    if root_abs.parent().is_none() {
        return Err("不能把磁盘根目录作为输出目录，请换一个单独的文件夹".to_string());
    }
    let exe_abs = std::path::absolute(exe_dir).unwrap_or_else(|_| exe_dir.to_path_buf());
    if root_abs == exe_abs {
        return Err(format!(
            "输出目录不能直接使用程序所在目录，请使用其下的子目录（例如 {}）",
            root_abs.join("output").display()
        ));
    }
    if let Some(g) = game_dir {
        let game_abs = std::path::absolute(g).unwrap_or_else(|_| g.to_path_buf());
        if root_abs == game_abs || game_abs.starts_with(&root_abs) {
            return Err("输出目录不能是游戏目录，也不能包含游戏目录，请换一个单独的文件夹".to_string());
        }
    }
    Ok(root_abs)
}

/// 清空并重建输出根目录下的 6 个生成子目录。
pub fn clean_output_dirs(root: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(root).map_err(|e| format!("无法创建输出目录 {}：{e}", root.display()))?;
    let layout = OutputLayout::new(root.to_path_buf());
    let mut cleaned = 0usize;
    for dir in layout.all_dirs() {
        if dir.exists() {
            std::fs::remove_dir_all(dir).map_err(|e| format!("清理 {} 失败：{e}", dir.display()))?;
            cleaned += 1;
        }
        std::fs::create_dir_all(dir).map_err(|e| format!("创建 {} 失败：{e}", dir.display()))?;
    }
    Ok(cleaned)
}

enum StepAbort {
    Fatal(String),
    Cancelled,
}

struct ToolOut {
    ok: bool,
    stdout: Vec<u8>,
    stderr: String,
    code: Option<i32>,
}

fn os(s: impl AsRef<OsStr>) -> OsString {
    s.as_ref().to_os_string()
}

fn run_tool(program: &Path, args: &[OsString], cwd: Option<&Path>) -> Result<ToolOut, String> {
    let mut cmd = hidden_command(program);
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let out = cmd.output().map_err(|e| format!("无法启动 {}：{e}", program.display()))?;
    Ok(ToolOut {
        ok: out.status.success(),
        stdout: out.stdout,
        stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        code: out.status.code(),
    })
}

fn tool_failure(program: &Path, out: &ToolOut) -> String {
    let name = program.file_name().and_then(|s| s.to_str()).unwrap_or("thtk");
    let stderr = first_line(&out.stderr);
    match out.code {
        Some(c) if !stderr.is_empty() => format!("{name} 退出码 {c}：{stderr}"),
        Some(c) => format!("{name} 退出码 {c}"),
        None => format!("{name} 被终止"),
    }
}

fn first_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() > 200 {
        line.chars().take(200).collect::<String>() + "…"
    } else {
        line.to_string()
    }
}

fn lower_name(path: &Path) -> String {
    path.file_name().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn top_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect(),
        Err(_) => Vec::new(),
    };
    files.sort_by_key(|p| lower_name(p));
    files
}

fn read_magic(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = [0u8; 4];
    file.read_exact(&mut buf).ok()?;
    Some(buf.to_vec())
}

fn collect_text_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_text_files(&p, out);
        } else if p.is_file() && encoding::is_text_extension(&p) && lower_name(&p) != ".gitignore" {
            out.push(p);
        }
    }
}

struct Runner<'a> {
    cfg: &'a Config,
    exe_dir: &'a Path,
    game: GameInfo,
    tools: &'a Tools,
    cancel: &'a AtomicBool,
    emit: &'a mut dyn FnMut(Event),
    stats: Stats,
    warnings: usize,
    started: Instant,
    output_root: PathBuf,
    layout: Option<OutputLayout>,
}

impl<'a> Runner<'a> {
    fn log(&mut self, level: Level, message: impl Into<String>) {
        (self.emit)(Event::Log { level, message: message.into() });
    }

    fn warn(&mut self, message: impl Into<String>) {
        self.warnings += 1;
        self.log(Level::Warn, message);
    }

    fn step_start(&mut self, id: &str) {
        let label = STEP_DEFS.iter().find(|(sid, _)| *sid == id).map(|(_, l)| *l).unwrap_or(id);
        (self.emit)(Event::StepStart { step: id.to_string(), label: label.to_string() });
    }

    fn step_done(&mut self, id: &str, status: StepStatus, detail: impl Into<String>) {
        (self.emit)(Event::StepDone { step: id.to_string(), status, detail: detail.into() });
    }

    fn progress(&mut self, step: &str, current: usize, total: usize) {
        (self.emit)(Event::Progress { step: step.to_string(), current, total });
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn layout(&self) -> &OutputLayout {
        self.layout.as_ref().expect("layout prepared")
    }

    fn source_dir(&self) -> PathBuf {
        if self.game.loose {
            PathBuf::from(&self.game.game_dir)
        } else {
            self.layout().workspace.clone()
        }
    }

    fn make_report(&self, ok: bool, cancelled: bool, error: Option<String>) -> RunReport {
        RunReport {
            ok,
            cancelled,
            error,
            stats: self.stats.clone(),
            warnings: self.warnings,
            duration_ms: self.started.elapsed().as_millis(),
            output_dir: self.output_root.display().to_string(),
            game: self.game.display_name.clone(),
        }
    }

    fn emit_finished(&mut self, report: &RunReport) {
        (self.emit)(Event::Finished { report: report.clone() });
    }

    fn fail_after(&mut self, id: &str, message: String) -> RunReport {
        self.log(Level::Error, message.clone());
        self.step_done(id, StepStatus::Error, message.clone());
        let report = self.make_report(false, false, Some(message));
        self.emit_finished(&report);
        report
    }

    fn cancelled_after(&mut self, id: &str) -> RunReport {
        self.step_done(id, StepStatus::Cancelled, "用户已停止");
        let report = self.make_report(false, true, None);
        self.emit_finished(&report);
        report
    }

    fn cancelled_before(&mut self, id: &str) -> RunReport {
        self.step_done(id, StepStatus::Cancelled, "用户已停止");
        let report = self.make_report(false, true, None);
        self.emit_finished(&report);
        report
    }

    // ---------- steps ----------

    fn step_prepare(&mut self) -> Result<(StepStatus, String), StepAbort> {
        let game_dir = PathBuf::from(&self.game.game_dir);
        let root = validate_output_root(self.cfg, self.exe_dir, Some(&game_dir)).map_err(StepAbort::Fatal)?;
        let cleaned = if self.cfg.steps.clean_before {
            Some(clean_output_dirs(&root).map_err(StepAbort::Fatal)?)
        } else {
            let layout = OutputLayout::new(root.clone());
            for dir in layout.all_dirs() {
                std::fs::create_dir_all(dir).map_err(|e| StepAbort::Fatal(format!("创建 {} 失败：{e}", dir.display())))?;
            }
            None
        };
        self.output_root = root.clone();
        self.layout = Some(OutputLayout::new(root.clone()));
        let detail = match cleaned {
            Some(_) => format!("输出目录已清空：{}", root.display()),
            None => format!("输出目录：{}", root.display()),
        };
        Ok((StepStatus::Done, detail))
    }

    fn step_dat(&mut self) -> Result<(StepStatus, String), StepAbort> {
        if !self.cfg.steps.dat {
            return Ok((StepStatus::Skip, "已在配置中关闭".to_string()));
        }
        let dat_files = self.game.dat_files.clone();
        if dat_files.is_empty() {
            return Ok((StepStatus::Skip, "未找到数据包，将直接读取游戏目录中的散装文件".to_string()));
        }
        let game_dir = PathBuf::from(&self.game.game_dir);
        let workspace = self.layout().workspace.clone();
        let total = dat_files.len();
        let mut pkgl_count = 0usize;
        for (i, rel) in dat_files.iter().enumerate() {
            if self.cancelled() {
                return Err(StepAbort::Cancelled);
            }
            let archive = game_dir.join(rel);
            let magic = read_magic(&archive);
            if magic.as_deref() == Some(b"PKGL") {
                let Some(nc) = self.tools.thdat_nc() else {
                    return Err(StepAbort::Fatal(format!(
                        "{rel} 是 TH06 原典/新典的 PKGL 归档，需要 thdat-nc 作为后端。thdat-nc 是 Renko6626 的第三方工具（https://github.com/Renko6626/thdat-nc），请把 thdat-nc.exe 放到 thunpack.exe 同目录、thtk 工具目录或 PATH 中，或在「高级设置」中指定路径；也可以改用 th06nc-extractor 解包原典/新典"
                    )));
                };
                self.log(Level::Info, format!("解包 {rel}（PKGL，使用 thdat-nc：Renko6626/thdat-nc）"));
                let args = vec![
                    os("-x"),
                    os("-C"),
                    os(&workspace),
                    os(&archive),
                ];
                let out = run_tool(nc, &args, None).map_err(StepAbort::Fatal)?;
                if !out.ok {
                    return Err(StepAbort::Fatal(format!("解包 {rel} 失败：{}", tool_failure(nc, &out))));
                }
                pkgl_count += 1;
            } else {
                self.log(Level::Info, format!("解包 {rel}"));
                let args = vec![
                    os("-x"),
                    os(self.game.version_arg.as_str()),
                    os(&archive),
                    os("-C"),
                    os(&workspace),
                ];
                let out = run_tool(self.tools.thdat(), &args, None).map_err(StepAbort::Fatal)?;
                if !out.ok {
                    return Err(StepAbort::Fatal(format!(
                        "解包 {rel} 失败：{}",
                        tool_failure(self.tools.thdat(), &out)
                    )));
                }
            }
            self.progress("dat", i + 1, total);
        }
        let count = top_files(&workspace).len();
        let subject = if total == 1 {
            dat_files[0].clone()
        } else {
            format!("{total} 个数据包")
        };
        let mut detail = format!("已解压 {subject}（{count} 个文件 → data/）");
        if pkgl_count > 0 {
            detail.push_str(&format!("，其中 {pkgl_count} 个 PKGL 由 thdat-nc 解包"));
        }
        Ok((StepStatus::Done, detail))
    }

    fn step_anm(&mut self) -> Result<(StepStatus, String), StepAbort> {
        if !self.cfg.steps.anm {
            return Ok((StepStatus::Skip, "已在配置中关闭".to_string()));
        }
        let anm_dir = self.layout().anm.clone();
        let src = self.source_dir();
        let files: Vec<PathBuf> = top_files(&src)
            .into_iter()
            .filter(|p| lower_name(p).ends_with(".anm"))
            .collect();
        if files.is_empty() {
            return Ok((StepStatus::Skip, "没有找到 .anm 文件".to_string()));
        }
        let total = files.len();
        let mut ok_count = 0usize;
        let mut step_warn = 0usize;
        let mut list_bytes: Vec<u8> = Vec::new();
        for (i, file) in files.iter().enumerate() {
            if self.cancelled() {
                return Err(StepAbort::Cancelled);
            }
            let name = file.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let args = vec![os("-x"), os(self.game.version_arg.as_str()), os(file), os("-ouuv")];
            match run_tool(self.tools.thanm(), &args, Some(&anm_dir)) {
                Ok(out) if out.ok => ok_count += 1,
                Ok(out) => {
                    step_warn += 1;
                    self.warn(format!("thanm 解包 {name} 失败：{}", tool_failure(self.tools.thanm(), &out)));
                }
                Err(e) => {
                    step_warn += 1;
                    self.warn(format!("thanm 解包 {name} 失败：{e}"));
                }
            }
            let largs = vec![os("-l"), os(self.game.version_arg.as_str()), os("-ouv"), os(file)];
            match run_tool(self.tools.thanm(), &largs, Some(&anm_dir)) {
                Ok(out) if out.ok => list_bytes.extend_from_slice(&out.stdout),
                Ok(out) => {
                    step_warn += 1;
                    self.warn(format!("thanm 列出 {name} 失败：{}", tool_failure(self.tools.thanm(), &out)));
                }
                Err(e) => {
                    step_warn += 1;
                    self.warn(format!("thanm 列出 {name} 失败：{e}"));
                }
            }
            self.progress("anm", i + 1, total);
        }
        if !list_bytes.is_empty() {
            std::fs::write(anm_dir.join("anm.txt"), &list_bytes)
                .map_err(|e| StepAbort::Fatal(format!("写入 anm.txt 失败：{e}")))?;
        }
        self.stats.anm_files += ok_count;
        if ok_count == 0 && step_warn > 0 {
            return Ok((StepStatus::Warn, format!("{} 个 ANM 全部解包失败，请检查版本/文件是否完整", total)));
        }
        let status = if step_warn > 0 { StepStatus::Warn } else { StepStatus::Done };
        Ok((status, format!("{ok_count} / {total} 个 ANM 已解包（图片在 anm/，清单在 anm/anm.txt）")))
    }

    fn step_msg(&mut self) -> Result<(StepStatus, String), StepAbort> {
        if !self.cfg.steps.msg {
            return Ok((StepStatus::Skip, "已在配置中关闭".to_string()));
        }
        let msg_dir = self.layout().msg.clone();
        let src = self.source_dir();
        let files: Vec<(PathBuf, bool)> = top_files(&src)
            .into_iter()
            .filter_map(|p| classify_msg(&lower_name(&p)).map(|ending| (p, ending)))
            .collect();
        if files.is_empty() {
            return Ok((StepStatus::Skip, "没有找到 .msg / msg*.dat 文件".to_string()));
        }
        let total = files.len();
        let mut ok_count = 0usize;
        let mut step_warn = 0usize;
        for (i, (file, ending)) in files.iter().enumerate() {
            if self.cancelled() {
                return Err(StepAbort::Cancelled);
            }
            let name = file.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("msg");
            let out_path = msg_dir.join(format!("{stem}.txt"));
            let mut args = Vec::new();
            if *ending {
                args.push(os("-e"));
            }
            args.push(os("-d"));
            args.push(os(self.game.version_arg.as_str()));
            args.push(os(file));
            args.push(os(&out_path));
            match run_tool(self.tools.thmsg(), &args, None) {
                Ok(out) if out.ok => ok_count += 1,
                Ok(out) => {
                    step_warn += 1;
                    let _ = std::fs::remove_file(&out_path);
                    self.warn(format!("thmsg 解包 {name} 失败：{}", tool_failure(self.tools.thmsg(), &out)));
                }
                Err(e) => {
                    step_warn += 1;
                    let _ = std::fs::remove_file(&out_path);
                    self.warn(format!("thmsg 解包 {name} 失败：{e}"));
                }
            }
            self.progress("msg", i + 1, total);
        }
        self.stats.msg_files += ok_count;
        if ok_count == 0 && step_warn > 0 {
            return Ok((StepStatus::Warn, format!("{} 个 MSG 全部解包失败", total)));
        }
        let status = if step_warn > 0 { StepStatus::Warn } else { StepStatus::Done };
        Ok((status, format!("{ok_count} / {total} 个 MSG 文本已解包 → msg/")))
    }

    fn step_ecl(&mut self) -> Result<(StepStatus, String), StepAbort> {
        if !self.cfg.steps.ecl {
            return Ok((StepStatus::Skip, "已在配置中关闭".to_string()));
        }
        let ecl_dir = self.layout().ecl.clone();
        let src = self.source_dir();
        let files: Vec<PathBuf> = top_files(&src)
            .into_iter()
            .filter(|p| lower_name(p).ends_with(".ecl"))
            .collect();
        if files.is_empty() {
            return Ok((StepStatus::Skip, "没有找到 .ecl 文件".to_string()));
        }
        let total = files.len();
        let mut ok_count = 0usize;
        let mut step_warn = 0usize;
        for (i, file) in files.iter().enumerate() {
            if self.cancelled() {
                return Err(StepAbort::Cancelled);
            }
            let name = file.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("script");
            let out_path = ecl_dir.join(format!("{stem}.txt"));
            let args = vec![
                os("-d"),
                os(self.game.version_arg.as_str()),
                os(file),
                os("-rxj"),
                os(&out_path),
            ];
            match run_tool(self.tools.thecl(), &args, None) {
                Ok(out) if out.ok => ok_count += 1,
                Ok(out) => {
                    step_warn += 1;
                    let _ = std::fs::remove_file(&out_path);
                    self.warn(format!("thecl 解包 {name} 失败：{}", tool_failure(self.tools.thecl(), &out)));
                }
                Err(e) => {
                    step_warn += 1;
                    let _ = std::fs::remove_file(&out_path);
                    self.warn(format!("thecl 解包 {name} 失败：{e}"));
                }
            }
            self.progress("ecl", i + 1, total);
        }
        self.stats.ecl_files += ok_count;
        if ok_count == 0 && step_warn > 0 {
            return Ok((StepStatus::Warn, format!("{} 个 ECL 全部解包失败", total)));
        }
        let status = if step_warn > 0 { StepStatus::Warn } else { StepStatus::Done };
        Ok((status, format!("{ok_count} / {total} 个 ECL 脚本已解包 → ecl/")))
    }

    fn step_encoding(&mut self) -> Result<(StepStatus, String), StepAbort> {
        if !self.cfg.steps.encoding {
            return Ok((StepStatus::Skip, "已在配置中关闭".to_string()));
        }
        let workspace = self.layout().workspace.clone();
        let msg_dir = self.layout().msg.clone();
        let mut files = Vec::new();
        collect_text_files(&workspace, &mut files);
        collect_text_files(&msg_dir, &mut files);
        if files.is_empty() {
            return Ok((StepStatus::Skip, "没有需要转换的文本文件".to_string()));
        }
        let total = files.len();
        let mut converted = 0usize;
        let mut step_warn = 0usize;
        for (i, file) in files.iter().enumerate() {
            if self.cancelled() {
                return Err(StepAbort::Cancelled);
            }
            match encoding::convert_file_to_utf8(file) {
                Ok(true) => {
                    converted += 1;
                    self.stats.encoded_files += 1;
                    self.log(Level::Info, format!("已转为 UTF-8：{}", file.display()));
                }
                Ok(false) => {}
                Err(e) => {
                    step_warn += 1;
                    self.warn(e);
                }
            }
            self.progress("encoding", i + 1, total);
        }
        let status = if step_warn > 0 { StepStatus::Warn } else { StepStatus::Done };
        let detail = if converted == 0 {
            "文本均为 UTF-8，无需转换".to_string()
        } else {
            format!("已转换 {converted} 个文本为 UTF-8")
        };
        Ok((status, detail))
    }

    fn step_bgm(&mut self) -> Result<(StepStatus, String), StepAbort> {
        if !self.cfg.steps.bgm {
            return Ok((StepStatus::Skip, "已在配置中关闭".to_string()));
        }
        let suffix = if self.game.trial { "_tr" } else { "" };
        let dat_name = format!("thbgm{suffix}.dat");
        let fmt_name = format!("thbgm{suffix}.fmt");
        let game_dir = PathBuf::from(&self.game.game_dir);
        let dat_path = game_dir.join(&dat_name);
        if !dat_path.is_file() {
            return Ok((StepStatus::Skip, format!("未找到 {dat_name}（TH06 的 BGM 为独立 WAV），跳过 BGM 抽取")));
        }
        let workspace = self.layout().workspace.clone();
        let fmt_path = [workspace.join(&fmt_name), game_dir.join(&fmt_name)]
            .into_iter()
            .find(|p| p.is_file());
        let Some(fmt_path) = fmt_path else {
            return Ok((StepStatus::Skip, format!("未找到 {fmt_name}，跳过 BGM 抽取")));
        };

        let bgm_dir = self.layout().bgm.clone();
        let ffmpeg = tools::resolve_ffmpeg(&self.cfg.ffmpeg_path, self.exe_dir);
        let want_mp3 = self.cfg.bgm.mp3;
        if want_mp3 && ffmpeg.is_none() {
            self.warn("未找到 ffmpeg，已跳过 MP3 转换（WAV 与曲目信息仍会生成）");
        }
        let use_mp3 = want_mp3 && ffmpeg.is_some();
        let result = bgm::extract_bgm(
            &fmt_path,
            &dat_path,
            &bgm_dir,
            self.cfg.bgm.loops,
            self.cfg.bgm.fade,
            ffmpeg.as_deref(),
            use_mp3,
            &self.cfg.bgm.mp3_bitrate,
            self.cancel,
            &mut *self.emit,
        )
        .map_err(StepAbort::Fatal)?;
        self.warnings += result.warnings;
        self.stats.bgm_tracks = result.tracks;
        self.stats.mp3_files = result.mp3s;
        if result.cancelled {
            return Err(StepAbort::Cancelled);
        }

        // 生成 BgmForAll+.ini 与 BgmList.txt
        let cmt_name = format!("musiccmt{suffix}.txt");
        let cmt_path = [workspace.join(&cmt_name), game_dir.join(&cmt_name)]
            .into_iter()
            .find(|p| p.is_file());
        let ini_path = bgm_dir.join("BgmForAll.ini");
        let mut meta_warn = 0usize;
        let listed = match bgm::build_bgm_metadata(&ini_path, cmt_path.as_deref(), &bgm_dir) {
            Ok(n) => {
                self.stats.bgm_tracks = n;
                n
            }
            Err(e) => {
                meta_warn += 1;
                self.warn(format!("生成曲目信息失败：{e}"));
                result.tracks
            }
        };
        let status = if result.warnings > 0 || meta_warn > 0 || (want_mp3 && !use_mp3) {
            StepStatus::Warn
        } else {
            StepStatus::Done
        };
        let mut detail = format!(
            "{listed} 首曲目 · WAV {} · MP3 {}{}",
            result.wavs,
            result.mp3s,
            if want_mp3 && !use_mp3 { "（未找到 ffmpeg）" } else { "" }
        );
        if !cmt_path.is_some() {
            detail.push_str(" · 未找到 musiccmt，曲目沿用文件名");
        }
        Ok((status, detail))
    }

    fn step_dialogue(&mut self) -> Result<(StepStatus, String), StepAbort> {
        if !self.cfg.steps.dialogue {
            return Ok((StepStatus::Skip, "已在配置中关闭".to_string()));
        }
        let msg_dir = self.layout().msg.clone();
        let dialogue_dir = self.layout().dialogue.clone();
        let has_msg = top_files(&msg_dir).iter().any(|p| lower_name(p).ends_with(".txt"));
        if !has_msg {
            return Ok((StepStatus::Skip, "msg/ 中没有可转换的对话文本".to_string()));
        }
        let count = crate::dialogue::process_dialogue_files(
            &self.game.version_arg,
            &msg_dir,
            &dialogue_dir,
            &mut *self.emit,
        )
        .map_err(StepAbort::Fatal)?;
        self.stats.dialogue_files = count;
        if count == 0 {
            return Ok((StepStatus::Skip, "没有可转换的对话文本".to_string()));
        }
        Ok((StepStatus::Done, format!("生成 {count} 个对话 wikitext → dialogue/")))
    }
}

/// 对 msg 文件分类：None=不处理，Some(true)=结局文本（thmsg -e），Some(false)=普通文本。
fn classify_msg(lower: &str) -> Option<bool> {
    let is_msg = lower.ends_with(".msg");
    let is_msg_dat = lower.starts_with("msg") && lower.ends_with(".dat");
    if !is_msg && !is_msg_dat {
        return None;
    }
    if lower.starts_with("staff") {
        return None;
    }
    if is_msg && lower.starts_with('e') {
        return Some(true);
    }
    if lower.starts_with("pl") || lower.starts_with("st") || lower.starts_with("msg") {
        return Some(false);
    }
    None
}

/// 执行完整解包流水线。无论成功失败都会发出 `Event::Finished`。
/// 闭包形式的 emitter 由调用方传入（CLI 打印 / GUI 收集日志）。
pub fn run_with(req: RunRequest, emit: &mut dyn FnMut(Event)) -> RunReport {
    let started = Instant::now();
    let output_root = req.cfg.effective_output_dir(req.exe_dir);
    let mut runner = Runner {
        cfg: req.cfg,
        exe_dir: req.exe_dir,
        game: req.game,
        tools: req.tools,
        cancel: req.cancel,
        emit,
        stats: Stats::default(),
        warnings: 0,
        started,
        output_root,
        layout: None,
    };

    runner.log(
        Level::Info,
        format!(
            "开始解包：{}（{}）",
            runner.game.display_name,
            runner.game.game_dir
        ),
    );
    if runner.game.loose {
        runner.log(Level::Info, "未找到数据包：将直接读取游戏目录中的散装 anm / msg / ecl 文件");
    }

    runner.step_start("prepare");
    match runner.step_prepare() {
        Ok((status, detail)) => runner.step_done("prepare", status, detail),
        Err(StepAbort::Cancelled) => return runner.cancelled_after("prepare"),
        Err(StepAbort::Fatal(msg)) => return runner.fail_after("prepare", msg),
    }

    for id in STEP_DEFS.iter().map(|(i, _)| *i).skip(1) {
        if runner.cancelled() {
            return runner.cancelled_before(id);
        }
        runner.step_start(id);
        let res: Result<(StepStatus, String), StepAbort> = match id {
            "dat" => runner.step_dat(),
            "anm" => runner.step_anm(),
            "msg" => runner.step_msg(),
            "ecl" => runner.step_ecl(),
            "encoding" => runner.step_encoding(),
            "bgm" => runner.step_bgm(),
            "dialogue" => runner.step_dialogue(),
            _ => Ok((StepStatus::Skip, String::new())),
        };
        match res {
            Ok((status, detail)) => runner.step_done(id, status, detail),
            Err(StepAbort::Cancelled) => return runner.cancelled_after(id),
            Err(StepAbort::Fatal(msg)) => return runner.fail_after(id, msg),
        }
    }

    let report = runner.make_report(true, false, None);
    runner.log(
        Level::Success,
        format!(
            "解包完成，用时 {:.1} 秒，输出目录：{}",
            report.duration_ms as f64 / 1000.0,
            report.output_dir
        ),
    );
    runner.emit_finished(&report);
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_msg_files() {
        assert_eq!(classify_msg("pl00.msg"), Some(false));
        assert_eq!(classify_msg("st01a.msg"), Some(false));
        assert_eq!(classify_msg("st01_00.msg"), Some(false));
        assert_eq!(classify_msg("msg1.dat"), Some(false));
        assert_eq!(classify_msg("e01.msg"), Some(true));
        assert_eq!(classify_msg("staff.msg"), None);
        assert_eq!(classify_msg("staff1.msg"), None);
        assert_eq!(classify_msg("musiccmt.txt"), None);
        assert_eq!(classify_msg("thbgm.fmt"), None);
    }

    #[test]
    fn output_guard_rejects_game_and_exe_dirs() {
        let dir = std::env::temp_dir().join(format!("thtk-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let game = dir.join("th18");
        let exe = dir.join("app");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&exe).unwrap();

        let mut cfg = Config::default();
        cfg.output_dir = game.display().to_string();
        assert!(validate_output_root(&cfg, &exe, Some(&game)).is_err());

        cfg.output_dir = dir.display().to_string(); // 包含游戏目录
        assert!(validate_output_root(&cfg, &exe, Some(&game)).is_err());

        cfg.output_dir = exe.display().to_string();
        assert!(validate_output_root(&cfg, &exe, None).is_err());

        cfg.output_dir = exe.join("output").display().to_string();
        assert!(validate_output_root(&cfg, &exe, Some(&game)).is_ok());

        cfg.output_dir = game.join("out").display().to_string();
        assert!(validate_output_root(&cfg, &exe, Some(&game)).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
