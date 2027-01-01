use crate::config::{self, Config};
use crate::event::{Event, Level, RunReport, STEP_DEFS};
use crate::game;
use crate::pipeline::{self, RunRequest};
use crate::tools;
use crate::util::{self, now_millis};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tiny_http::{Header, Request, Response, Server};

const INDEX_HTML: &str = include_str!("web/index.html");

#[derive(Clone, Debug, Serialize, Default)]
pub struct StepView {
    pub id: String,
    pub label: String,
    pub status: String,
    pub detail: String,
    pub current: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct LogEntry {
    pub ts: u64,
    pub level: Level,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct JobView {
    pub running: bool,
    pub started_ms: Option<u64>,
    pub finished_ms: Option<u64>,
    pub steps: Vec<StepView>,
    pub logs: Vec<LogEntry>,
    pub report: Option<RunReport>,
}

struct AppState {
    exe_dir: PathBuf,
    cfg_path: PathBuf,
    cfg: Mutex<Config>,
    job: Mutex<JobView>,
    cancel: Arc<AtomicBool>,
    shutdown: AtomicBool,
}

fn initial_steps() -> Vec<StepView> {
    STEP_DEFS
        .iter()
        .map(|(id, label)| StepView {
            id: id.to_string(),
            label: label.to_string(),
            status: "pending".to_string(),
            detail: String::new(),
            current: 0,
            total: 0,
        })
        .collect()
}

fn push_log(job: &mut JobView, level: Level, message: String) {
    job.logs.push(LogEntry { ts: now_millis(), level, message });
    if job.logs.len() > 1000 {
        let drain = job.logs.len() - 1000;
        job.logs.drain(0..drain);
    }
}

fn status_str(s: crate::event::StepStatus) -> &'static str {
    use crate::event::StepStatus::*;
    match s {
        Done => "done",
        Warn => "warn",
        Skip => "skip",
        Error => "error",
        Cancelled => "cancelled",
    }
}

fn apply_event(job: &mut JobView, ev: Event) {
    match ev {
        Event::StepStart { step, label } => {
            if let Some(s) = job.steps.iter_mut().find(|s| s.id == step) {
                s.label = label;
                s.status = "running".to_string();
                s.detail.clear();
                s.current = 0;
                s.total = 0;
            }
        }
        Event::StepDone { step, status, detail } => {
            if let Some(s) = job.steps.iter_mut().find(|s| s.id == step) {
                s.status = status_str(status).to_string();
                s.detail = detail;
            }
        }
        Event::Progress { step, current, total } => {
            if let Some(s) = job.steps.iter_mut().find(|s| s.id == step) {
                s.current = current;
                s.total = total;
            }
        }
        Event::Log { level, message } => push_log(job, level, message),
        Event::Finished { report } => {
            job.running = false;
            job.finished_ms = Some(now_millis());
            job.report = Some(report);
        }
    }
}

fn start_job(state: Arc<AppState>) -> Result<(), String> {
    let cfg = state.cfg.lock().map_err(|_| "配置状态异常".to_string())?.clone();
    if cfg.game_dir.trim().is_empty() {
        return Err("请先选择游戏目录".to_string());
    }
    let game_dir = PathBuf::from(&cfg.game_dir);
    let info = game::detect_game(&game_dir);
    if !info.ok {
        return Err(info.error.unwrap_or_else(|| "游戏目录无效".to_string()));
    }
    let tools = tools::resolve_tools(&cfg.tools_dir, &cfg.thdat_nc_path, &state.exe_dir)?;
    {
        let mut job = state.job.lock().map_err(|_| "任务状态异常".to_string())?;
        if job.running {
            return Err("已有解包任务正在进行".to_string());
        }
        *job = JobView {
            running: true,
            started_ms: Some(now_millis()),
            steps: initial_steps(),
            ..Default::default()
        };
        push_log(&mut job, Level::Info, "任务已启动".to_string());
    }
    state.cancel.store(false, Ordering::SeqCst);
    let cancel = state.cancel.clone();
    let worker_state = state.clone();
    std::thread::spawn(move || {
        let emit_state = worker_state.clone();
        let mut emit = move |ev: Event| {
            if let Ok(mut job) = emit_state.job.lock() {
                apply_event(&mut job, ev);
            }
        };
        let req = RunRequest {
            cfg: &cfg,
            exe_dir: &worker_state.exe_dir,
            game: info,
            tools: &tools,
            cancel: &cancel,
        };
        let report = pipeline::run_with(req, &mut emit);
        if let Ok(mut job) = worker_state.job.lock() {
            if job.running {
                job.running = false;
                job.finished_ms = Some(now_millis());
            }
            if job.report.is_none() {
                job.report = Some(report);
            }
        }
    });
    Ok(())
}

fn json_header() -> Header {
    Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..]).unwrap()
}

fn html_header() -> Header {
    Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]).unwrap()
}

fn no_store() -> Header {
    Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap()
}

fn respond_json(req: Request, status: u16, value: &impl Serialize) {
    let body = serde_json::to_string(value).unwrap_or_else(|_| "{\"ok\":false}".to_string());
    let resp = Response::from_string(body)
        .with_status_code(status)
        .with_header(json_header())
        .with_header(no_store());
    let _ = req.respond(resp);
}

fn respond_error(req: Request, message: impl Into<String>) {
    respond_json(req, 400, &json!({ "ok": false, "error": message.into() }));
}

fn read_json_body(req: &mut Request) -> Value {
    let mut body = String::new();
    let _ = req.as_reader().read_to_string(&mut body);
    serde_json::from_str(&body).unwrap_or(Value::Null)
}

fn state_json(state: &AppState) -> Value {
    let cfg = state.cfg.lock().map(|c| c.clone()).unwrap_or_default();
    let job = state.job.lock().map(|j| j.clone()).unwrap_or_default();
    let (tools_ok, tools_source, tools_error, thdat_nc) = match tools::resolve_tools(&cfg.tools_dir, &cfg.thdat_nc_path, &state.exe_dir) {
        Ok(t) => (true, Some(t.source), None, t.thdat_nc),
        Err(e) => (false, None, Some(e), None),
    };
    let ffmpeg = tools::resolve_ffmpeg(&cfg.ffmpeg_path, &state.exe_dir).map(|p| p.display().to_string());
    json!({
        "config": cfg,
        "config_path": state.cfg_path.display().to_string(),
        "exe_dir": state.exe_dir.display().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
        "tools": { "ok": tools_ok, "source": tools_source, "error": tools_error },
        "ffmpeg": ffmpeg,
        "thdat_nc": thdat_nc,
        "job": job,
    })
}

fn handle_request(mut req: Request, state: &Arc<AppState>) {
    let method = req.method().as_str().to_ascii_uppercase();
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();

    if method == "GET" && (path == "/" || path == "/index.html") {
        let resp = Response::from_string(INDEX_HTML)
            .with_header(html_header())
            .with_header(no_store());
        let _ = req.respond(resp);
        return;
    }
    if method == "GET" && path == "/favicon.ico" {
        let _ = req.respond(Response::empty(204));
        return;
    }
    if method == "GET" && path == "/api/state" {
        respond_json(req, 200, &state_json(state));
        return;
    }
    if method != "POST" {
        respond_error(req, "未知接口");
        return;
    }

    match path.as_str() {
        "/api/config" => {
            let body = read_json_body(&mut req);
            match serde_json::from_value::<Config>(body) {
                Ok(mut cfg) => {
                    cfg.normalize();
                    if let Err(e) = cfg.save(&state.cfg_path) {
                        respond_error(req, e);
                        return;
                    }
                    if let Ok(mut guard) = state.cfg.lock() {
                        *guard = cfg.clone();
                    }
                    respond_json(req, 200, &json!({ "ok": true, "config": cfg }));
                }
                Err(e) => respond_error(req, format!("配置格式错误：{e}")),
            }
        }
        "/api/detect" => {
            let body = read_json_body(&mut req);
            let dir = body.get("game_dir").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let info = game::detect_game(Path::new(&dir));
            respond_json(req, 200, &info);
        }
        "/api/pick" => {
            let body = read_json_body(&mut req);
            let kind = body.get("kind").and_then(|v| v.as_str()).unwrap_or("folder");
            let title = body
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("选择文件夹")
                .to_string();
            let start = body.get("start").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let mut dialog = rfd::FileDialog::new().set_title(&title);
            if !start.is_empty() {
                let start_path = Path::new(&start);
                let dir = if start_path.is_dir() {
                    Some(start_path.to_path_buf())
                } else {
                    start_path.parent().filter(|p| p.is_dir()).map(|p| p.to_path_buf())
                };
                if let Some(dir) = dir {
                    dialog = dialog.set_directory(dir);
                }
            }
            let picked = if kind == "file" { dialog.pick_file() } else { dialog.pick_folder() };
            respond_json(
                req,
                200,
                &json!({ "ok": true, "path": picked.map(|p| p.display().to_string()) }),
            );
        }
        "/api/run" => match start_job(state.clone()) {
            Ok(()) => respond_json(req, 200, &json!({ "ok": true })),
            Err(e) => respond_error(req, e),
        },
        "/api/stop" => {
            state.cancel.store(true, Ordering::SeqCst);
            respond_json(req, 200, &json!({ "ok": true }));
        }
        "/api/clean" => {
            let cfg = state.cfg.lock().map(|c| c.clone()).unwrap_or_default();
            let game_opt = if cfg.game_dir.trim().is_empty() {
                None
            } else {
                Some(PathBuf::from(&cfg.game_dir))
            };
            match pipeline::validate_output_root(&cfg, &state.exe_dir, game_opt.as_deref()) {
                Ok(root) => match pipeline::clean_output_dirs(&root) {
                    Ok(n) => respond_json(
                        req,
                        200,
                        &json!({ "ok": true, "path": root.display().to_string(), "cleaned": n }),
                    ),
                    Err(e) => respond_error(req, e),
                },
                Err(e) => respond_error(req, e),
            }
        }
        "/api/open" => {
            let body = read_json_body(&mut req);
            let cfg = state.cfg.lock().map(|c| c.clone()).unwrap_or_default();
            let target_str = body.get("path").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let target = if target_str.is_empty() {
                cfg.effective_output_dir(&state.exe_dir)
            } else {
                PathBuf::from(target_str)
            };
            if !target.exists() {
                let is_file = target.extension().is_some();
                if is_file {
                    if let Some(parent) = target.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                } else {
                    let _ = std::fs::create_dir_all(&target);
                }
            }
            match util::open_in_explorer(&target) {
                Ok(()) => respond_json(req, 200, &json!({ "ok": true })),
                Err(e) => respond_error(req, e),
            }
        }
        "/api/shutdown" => {
            state.shutdown.store(true, Ordering::SeqCst);
            state.cancel.store(true, Ordering::SeqCst);
            respond_json(req, 200, &json!({ "ok": true }));
        }
        _ => respond_error(req, "未知接口"),
    }
}

pub fn run_gui(no_open: bool, port: Option<u16>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径：{e}"))?;
    let exe_dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let cfg_path = config::pick_config_path(&exe_dir);
    let cfg = Config::load(&cfg_path);
    let server = Server::http(("127.0.0.1", port.unwrap_or(0)))
        .map_err(|e| format!("启动本地服务失败：{e}"))?;
    let addr = server.server_addr().to_ip().ok_or_else(|| "无法获取监听端口".to_string())?;
    let url = format!("http://{addr}/");
    println!("THBWiki 素材提取器已启动：{url}");
    println!("配置文件：{}", cfg_path.display());
    println!("保持本窗口打开；在页面点击“退出程序”或直接关闭本窗口即可结束。");
    if !no_open {
        util::open_url(&url);
    }
    let state = Arc::new(AppState {
        exe_dir,
        cfg_path,
        cfg: Mutex::new(cfg),
        job: Mutex::new(JobView::default()),
        cancel: Arc::new(AtomicBool::new(false)),
        shutdown: AtomicBool::new(false),
    });
    loop {
        if state.shutdown.load(Ordering::SeqCst) {
            break;
        }
        match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(req)) => handle_request(req, &state),
            Ok(None) => {}
            Err(_) => break,
        }
    }
    Ok(())
}
