mod bgm;
mod config;
mod dialogue;
mod encoding;
mod event;
mod game;
mod pipeline;
mod server;
mod tools;
mod util;

use clap::{Parser, Subcommand};
use config::Config;
use event::{Event, Level, RunReport, StepStatus, STEP_DEFS};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

#[derive(Parser)]
#[command(
    name = "thunpack",
    version,
    about = "东方素材提取器 · 东方正作一键解包（内置 thtk，无需 Python）"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// 启动本地图形界面（不带子命令时的默认行为）
    Gui {
        /// 启动后不自动打开浏览器
        #[arg(long)]
        no_open: bool,
        /// 固定监听端口（默认随机空闲端口）
        #[arg(long)]
        port: Option<u16>,
    },
    /// 命令行一键解包
    Unpack {
        /// 游戏目录（包含 thXX.exe）
        game_dir: PathBuf,
        /// 输出目录（默认读取配置，否则为程序目录/output）
        #[arg(long)]
        out: Option<PathBuf>,
        /// 解包前不清空输出目录
        #[arg(long)]
        no_clean: bool,
        #[arg(long)]
        no_dat: bool,
        #[arg(long)]
        no_anm: bool,
        #[arg(long)]
        no_msg: bool,
        #[arg(long)]
        no_ecl: bool,
        #[arg(long)]
        no_encoding: bool,
        #[arg(long)]
        no_bgm: bool,
        #[arg(long)]
        no_dialogue: bool,
        /// 同时把 BGM 转为 MP3（需要 ffmpeg）
        #[arg(long)]
        mp3: bool,
        /// 淡出时长（秒），默认 3.0
        #[arg(long)]
        fade: Option<f32>,
        /// BGM 循环次数（含首尾各一遍），默认 2
        #[arg(long)]
        loops: Option<u32>,
        /// MP3 码率，默认 320k
        #[arg(long)]
        bitrate: Option<String>,
        /// 自定义 thtk 工具目录（含 thanm.exe 等）
        #[arg(long)]
        tools_dir: Option<PathBuf>,
        /// 自定义 ffmpeg.exe 路径
        #[arg(long)]
        ffmpeg: Option<PathBuf>,
        /// 自定义 thdat-nc.exe 路径（可选，TH06 原典/新典 PKGL 归档后端，来源 Renko6626/thdat-nc）
        #[arg(long)]
        thdat_nc: Option<PathBuf>,
        /// 将本次参数写回配置文件
        #[arg(long)]
        save_config: bool,
    },
    /// 检测游戏版本与关键文件（输出 JSON）
    Detect { game_dir: PathBuf },
    /// 清空输出目录中的生成内容
    Clean {
        /// 输出目录（默认读取配置）
        #[arg(long)]
        out: Option<PathBuf>,
        /// 当前游戏目录（用于安全校验）
        #[arg(long)]
        game_dir: Option<PathBuf>,
    },
    /// 显示配置文件路径与当前配置
    Config,
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 把游戏文件夹直接拖到 exe 上时，等价于执行 `thunpack unpack <文件夹>`。
fn normalize_drag_drop_args(mut args: Vec<OsString>, is_dir: &dyn Fn(&Path) -> bool) -> Vec<OsString> {
    if args.len() == 2 {
        let raw = args[1].to_string_lossy();
        let known = ["gui", "unpack", "detect", "clean", "config", "help"];
        let is_subcommand = known.iter().any(|k| raw.eq_ignore_ascii_case(k));
        if !raw.starts_with('-') && !is_subcommand && is_dir(Path::new(&args[1])) {
            args.insert(1, OsString::from("unpack"));
        }
    }
    args
}

fn main() -> ExitCode {
    let args = normalize_drag_drop_args(std::env::args_os().collect(), &|p| p.is_dir());
    let cli = Cli::parse_from(args);
    match cli.command.unwrap_or(Cmd::Gui { no_open: false, port: None }) {
        Cmd::Gui { no_open, port } => match server::run_gui(no_open, port) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("错误：{e}");
                ExitCode::FAILURE
            }
        },
        Cmd::Unpack {
            game_dir,
            out,
            no_clean,
            no_dat,
            no_anm,
            no_msg,
            no_ecl,
            no_encoding,
            no_bgm,
            no_dialogue,
            mp3,
            fade,
            loops,
            bitrate,
            tools_dir,
            ffmpeg,
            thdat_nc,
            save_config,
        } => cmd_unpack(UnpackArgs {
            game_dir,
            out,
            no_clean,
            no_dat,
            no_anm,
            no_msg,
            no_ecl,
            no_encoding,
            no_bgm,
            no_dialogue,
            mp3,
            fade,
            loops,
            bitrate,
            tools_dir,
            ffmpeg,
            thdat_nc,
            save_config,
        }),
        Cmd::Detect { game_dir } => {
            let info = game::detect_game(&game_dir);
            match serde_json::to_string_pretty(&info) {
                Ok(text) => {
                    println!("{text}");
                    if info.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
                }
                Err(e) => {
                    eprintln!("序列化失败：{e}");
                    ExitCode::FAILURE
                }
            }
        }
        Cmd::Clean { out, game_dir } => {
            let dir = exe_dir();
            let path = config::pick_config_path(&dir);
            let mut cfg = Config::load(&path);
            if let Some(out) = out {
                cfg.output_dir = std::path::absolute(&out).unwrap_or(out).display().to_string();
            }
            let game_opt = game_dir.or_else(|| {
                if cfg.game_dir.is_empty() { None } else { Some(PathBuf::from(&cfg.game_dir)) }
            });
            match pipeline::validate_output_root(&cfg, &dir, game_opt.as_deref()) {
                Ok(root) => match pipeline::clean_output_dirs(&root) {
                    Ok(n) => {
                        println!("已清空 {} 个生成子目录：{}", n, root.display());
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("清理失败：{e}");
                        ExitCode::FAILURE
                    }
                },
                Err(e) => {
                    eprintln!("错误：{e}");
                    ExitCode::FAILURE
                }
            }
        }
        Cmd::Config => {
            let dir = exe_dir();
            let path = config::pick_config_path(&dir);
            let cfg = Config::load(&path);
            println!("# 配置文件：{}", path.display());
            println!("# 程序目录：{}", dir.display());
            match toml::to_string_pretty(&cfg) {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("序列化失败：{e}");
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
    }
}

struct UnpackArgs {
    game_dir: PathBuf,
    out: Option<PathBuf>,
    no_clean: bool,
    no_dat: bool,
    no_anm: bool,
    no_msg: bool,
    no_ecl: bool,
    no_encoding: bool,
    no_bgm: bool,
    no_dialogue: bool,
    mp3: bool,
    fade: Option<f32>,
    loops: Option<u32>,
    bitrate: Option<String>,
    tools_dir: Option<PathBuf>,
    ffmpeg: Option<PathBuf>,
    thdat_nc: Option<PathBuf>,
    save_config: bool,
}

fn cmd_unpack(args: UnpackArgs) -> ExitCode {
    let dir = exe_dir();
    let cfg_path = config::pick_config_path(&dir);
    let mut cfg = Config::load(&cfg_path);

    let game_dir = std::path::absolute(&args.game_dir).unwrap_or(args.game_dir);
    cfg.game_dir = game_dir.display().to_string();
    let recent_dir = cfg.game_dir.clone();
    cfg.push_recent(&recent_dir);
    if let Some(out) = args.out {
        cfg.output_dir = std::path::absolute(&out).unwrap_or(out).display().to_string();
    }
    if args.no_clean {
        cfg.steps.clean_before = false;
    }
    if args.no_dat {
        cfg.steps.dat = false;
    }
    if args.no_anm {
        cfg.steps.anm = false;
    }
    if args.no_msg {
        cfg.steps.msg = false;
    }
    if args.no_ecl {
        cfg.steps.ecl = false;
    }
    if args.no_encoding {
        cfg.steps.encoding = false;
    }
    if args.no_bgm {
        cfg.steps.bgm = false;
    }
    if args.no_dialogue {
        cfg.steps.dialogue = false;
    }
    cfg.bgm.mp3 = args.mp3;
    if let Some(f) = args.fade {
        cfg.bgm.fade = f;
    }
    if let Some(l) = args.loops {
        cfg.bgm.loops = l;
    }
    if let Some(b) = args.bitrate {
        cfg.bgm.mp3_bitrate = b;
    }
    if let Some(t) = args.tools_dir {
        cfg.tools_dir = t.display().to_string();
    }
    if let Some(f) = args.ffmpeg {
        cfg.ffmpeg_path = f.display().to_string();
    }
    if let Some(p) = args.thdat_nc {
        cfg.thdat_nc_path = p.display().to_string();
    }
    cfg.normalize();

    let info = game::detect_game(&game_dir);
    if !info.ok {
        eprintln!("错误：{}", info.error.unwrap_or_else(|| "游戏目录无效".to_string()));
        return ExitCode::FAILURE;
    }
    let tools = match tools::resolve_tools(&cfg.tools_dir, &cfg.thdat_nc_path, &dir) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("错误：{e}");
            return ExitCode::FAILURE;
        }
    };
    if args.save_config {
        if let Err(e) = cfg.save(&cfg_path) {
            eprintln!("警告：保存配置失败：{e}");
        } else {
            println!("已保存配置：{}", cfg_path.display());
        }
    }

    let cancel = AtomicBool::new(false);
    let mut emit = |ev: Event| match ev {
        Event::StepStart { label, .. } => println!("\n== {label} =="),
        Event::StepDone { step, status, detail } => {
            let label = STEP_DEFS.iter().find(|(id, _)| *id == step).map(|(_, l)| *l).unwrap_or(&step);
            let tag = match status {
                StepStatus::Done => "完成",
                StepStatus::Warn => "警告",
                StepStatus::Skip => "跳过",
                StepStatus::Error => "失败",
                StepStatus::Cancelled => "取消",
            };
            println!("[{tag}] {label}：{detail}");
        }
        Event::Log { level, message } => {
            let tag = match level {
                Level::Info => "INFO",
                Level::Success => "OK",
                Level::Warn => "WARN",
                Level::Error => "ERROR",
            };
            println!("  [{tag}] {message}");
        }
        Event::Progress { .. } | Event::Finished { .. } => {}
    };

    let req = pipeline::RunRequest {
        cfg: &cfg,
        exe_dir: &dir,
        game: info,
        tools: &tools,
        cancel: &cancel,
    };
    let report = pipeline::run_with(req, &mut emit);
    print_report(&report);
    if report.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn print_report(r: &RunReport) {
    println!("\n================ 结果 ================");
    let secs = r.duration_ms as f64 / 1000.0;
    if r.ok {
        println!("✔ 解包完成（{secs:.1} 秒）");
    } else if r.cancelled {
        println!("■ 已取消（{secs:.1} 秒），输出可能不完整");
    } else {
        println!("✘ 解包失败（{secs:.1} 秒）");
        if let Some(e) = &r.error {
            println!("原因：{e}");
        }
    }
    let s = &r.stats;
    let mut parts = Vec::new();
    if s.anm_files > 0 {
        parts.push(format!("ANM {}", s.anm_files));
    }
    if s.msg_files > 0 {
        parts.push(format!("MSG {}", s.msg_files));
    }
    if s.ecl_files > 0 {
        parts.push(format!("ECL {}", s.ecl_files));
    }
    if s.bgm_tracks > 0 {
        parts.push(format!("BGM {}", s.bgm_tracks));
    }
    if s.mp3_files > 0 {
        parts.push(format!("MP3 {}", s.mp3_files));
    }
    if s.dialogue_files > 0 {
        parts.push(format!("对话 {}", s.dialogue_files));
    }
    if !parts.is_empty() {
        println!("产出：{}", parts.join(" · "));
    }
    if r.warnings > 0 {
        println!("警告：{} 条（见上方 WARN 日志）", r.warnings);
    }
    if !r.output_dir.is_empty() {
        println!("输出：{}", r.output_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn drag_dropped_folder_becomes_unpack() {
        let args = normalize_drag_drop_args(os(&["thunpack.exe", r"D:\Touhou\th20"]), &|_| true);
        assert_eq!(args, os(&["thunpack.exe", "unpack", r"D:\Touhou\th20"]));
    }

    #[test]
    fn drag_drop_ignores_flags_subcommands_and_files() {
        let flags = normalize_drag_drop_args(os(&["thunpack.exe", "--help"]), &|_| true);
        assert_eq!(flags, os(&["thunpack.exe", "--help"]));

        let detect = normalize_drag_drop_args(os(&["thunpack.exe", "detect"]), &|_| true);
        assert_eq!(detect, os(&["thunpack.exe", "detect"]));

        let file = normalize_drag_drop_args(os(&["thunpack.exe", r"D:\a.txt"]), &|_| false);
        assert_eq!(file, os(&["thunpack.exe", r"D:\a.txt"]));
    }
}
