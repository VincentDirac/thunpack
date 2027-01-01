use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Success,
    Warn,
    Error,
}

/// 流水线步骤定义（顺序即执行顺序）。
pub const STEP_DEFS: &[(&str, &str)] = &[
    ("prepare", "准备输出目录"),
    ("dat", "解包 DAT 数据包"),
    ("anm", "解包 ANM 图片"),
    ("msg", "解包 MSG 文本"),
    ("ecl", "解包 ECL 脚本"),
    ("encoding", "转换文本编码"),
    ("bgm", "抽取 BGM 与曲目信息"),
    ("dialogue", "生成对话 Wikitext"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Done,
    Warn,
    Skip,
    Error,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct Stats {
    pub anm_files: usize,
    pub msg_files: usize,
    pub ecl_files: usize,
    pub encoded_files: usize,
    pub bgm_tracks: usize,
    pub mp3_files: usize,
    pub dialogue_files: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct RunReport {
    pub ok: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    pub stats: Stats,
    pub warnings: usize,
    pub duration_ms: u128,
    pub output_dir: String,
    pub game: String,
}

impl Default for RunReport {
    fn default() -> Self {
        Self {
            ok: false,
            cancelled: false,
            error: None,
            stats: Stats::default(),
            warnings: 0,
            duration_ms: 0,
            output_dir: String::new(),
            game: String::new(),
        }
    }
}

/// 引擎向外发出的进度事件（CLI 打印 / GUI 推送共用）。
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    StepStart { step: String, label: String },
    StepDone { step: String, status: StepStatus, detail: String },
    Progress { step: String, current: usize, total: usize },
    Log { level: Level, message: String },
    Finished { report: RunReport },
}
