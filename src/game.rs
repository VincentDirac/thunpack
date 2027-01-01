use regex::Regex;
use serde::Serialize;
use std::path::Path;

/// thtk 支持的版本号（含小数点作品的整数写法，如 75=TH07.5）。
pub const SUPPORTED_VERSIONS: &[u32] = &[
    6, 7, 75, 8, 9, 95, 10, 103, 105, 11, 12, 123, 125, 128, 13, 14, 143, 15, 16, 165, 17, 18, 185,
    19, 20,
];

/// 中文作品名（用于对话 wikitext 的 BGM 模板及界面展示）。
const TITLES: &[(u32, &str)] = &[
    (6, "红魔乡"),
    (7, "妖妖梦"),
    (75, "萃梦想"),
    (8, "永夜抄"),
    (9, "花映塚"),
    (95, "文花帖"),
    (10, "风神录"),
    (103, "稀翁玉"),
    (105, "DS文花帖"),
    (11, "地灵殿"),
    (12, "星莲船"),
    (123, "DS文花帖"),
    (125, "文花帖DS"),
    (128, "妖精大战争"),
    (13, "神灵庙"),
    (14, "辉针城"),
    (143, "弹幕天邪鬼"),
    (15, "绀珠传"),
    (16, "天空璋"),
    (165, "秘封噩梦日记"),
    (17, "鬼形兽"),
    (18, "虹龙洞"),
    (185, "弹幕狂想曲"),
    (19, "兽王园"),
    (20, "锦上京"),
];

pub fn title_for_version(version: u32) -> Option<&'static str> {
    TITLES.iter().find(|(v, _)| *v == version).map(|(_, name)| *name)
}

#[derive(Clone, Debug, Serialize)]
pub struct GameInfo {
    pub ok: bool,
    pub error: Option<String>,
    pub game_dir: String,
    /// 纯数字版本，例如 "18"。
    pub version: String,
    /// 传给 thtk 的版本参数，例如 "18"、"6"。
    pub version_arg: String,
    /// 作品中文名，例如 "虹龙洞"。
    pub title: String,
    pub trial: bool,
    /// 界面展示用名称，例如 "东方虹龙洞 · TH18 · 正式版"。
    pub display_name: String,
    pub exe_name: String,
    /// 数据包文件名；散装文件游戏（如 TH06）为 null。
    pub dat_file: Option<String>,
    /// 是否需要直接读取游戏目录中的散装 anm/msg/ecl。
    pub loose: bool,
    /// 是否找到 thbgm*.dat。
    pub has_bgm: bool,
    pub notes: Vec<String>,
}

impl GameInfo {
    fn err(dir: &Path, message: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(message.into()),
            game_dir: dir.display().to_string(),
            version: String::new(),
            version_arg: String::new(),
            title: String::new(),
            trial: false,
            display_name: String::new(),
            exe_name: String::new(),
            dat_file: None,
            loose: false,
            has_bgm: false,
            notes: Vec::new(),
        }
    }
}

pub fn display_version(version: u32) -> String {
    if version < 10 { format!("0{version}") } else { version.to_string() }
}

pub fn detect_game(dir: &Path) -> GameInfo {
    let dir = dir.to_path_buf();
    if dir.as_os_str().is_empty() {
        return GameInfo::err(&dir, "请先选择游戏目录");
    }
    if !dir.is_dir() {
        return GameInfo::err(&dir, format!("目录不存在：{}", dir.display()));
    }

    let re = Regex::new(r"(?i)^th(\d{2,3})(tr)?$").unwrap();
    let mut candidates: Vec<(u32, bool, String)> = Vec::new();
    let mut found_exes: Vec<String> = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) => return GameInfo::err(&dir, format!("无法读取目录：{e}")),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if !ext.eq_ignore_ascii_case("exe") {
            continue;
        }
        let stem = file_stem(&path);
        let lower = stem.to_ascii_lowercase();
        if lower.starts_with("th") {
            found_exes.push(file_name(&path));
        }
        if let Some(caps) = re.captures(&stem) {
            let ver: u32 = caps[1].parse().unwrap_or(0);
            let trial = caps.get(2).is_some();
            if SUPPORTED_VERSIONS.contains(&ver) {
                candidates.push((ver, trial, stem.clone()));
            }
        }
    }

    if candidates.is_empty() {
        let msg = if found_exes.is_empty() {
            "未在该目录中找到 thXX.exe，请确认选择了正确的游戏文件夹".to_string()
        } else {
            format!(
                "目录中的可执行文件不受支持（可能为格斗作或旧作）：{}",
                found_exes.join("、")
            )
        };
        return GameInfo::err(&dir, msg);
    }

    // 优先正式版，其次版本号更高的；再按文件名排序保证稳定
    candidates.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| b.0.cmp(&a.0))
            .then_with(|| a.2.to_ascii_lowercase().cmp(&b.2.to_ascii_lowercase()))
    });
    let (ver_num, trial, stem) = candidates[0].clone();
    let version = display_version(ver_num);
    let version_arg = ver_num.to_string();
    let title = title_for_version(ver_num).unwrap_or("未知作品").to_string();
    let dat_name = format!("{stem}.dat");
    let dat_path = dir.join(&dat_name);
    let dat_file = if dat_path.is_file() { Some(dat_name.clone()) } else { None };
    let loose = dat_file.is_none();
    let bgm_dat = if trial { "thbgm_tr.dat" } else { "thbgm.dat" };
    let has_bgm = dir.join(bgm_dat).is_file();
    let edition = if trial { "体验版" } else { "正式版" };
    let display_name = format!("东方{title} · TH{version} · {edition}");

    let mut notes = Vec::new();
    if loose {
        notes.push(format!(
            "未找到 {dat_name}，将直接读取游戏目录中的散装 anm / msg / ecl 文件"
        ));
    }
    if !has_bgm {
        notes.push("未找到 thbgm.dat，将跳过 BGM 抽取（TH06 的 BGM 为独立 WAV 文件）".to_string());
    }

    GameInfo {
        ok: true,
        error: None,
        game_dir: dir.display().to_string(),
        version,
        version_arg,
        title,
        trial,
        display_name,
        exe_name: format!("{stem}.exe"),
        dat_file,
        loose,
        has_bgm,
        notes,
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string()
}

fn file_name(path: &Path) -> String {
    path.file_name().and_then(|s| s.to_str()).unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_game(name: &str, files: &[&str]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("thtk-unpack-game-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in files {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        dir
    }

    #[test]
    fn detects_formal_game_and_prefers_formal_over_trial() {
        let dir = temp_game("th18", &["th18.exe", "th18tr.exe", "th18.dat", "thbgm.dat", "th18c.exe"]);
        let info = detect_game(&dir);
        assert!(info.ok, "{:?}", info.error);
        assert_eq!(info.version, "18");
        assert_eq!(info.title, "虹龙洞");
        assert!(!info.trial);
        assert_eq!(info.dat_file.as_deref(), Some("th18.dat"));
        assert!(info.has_bgm);
        assert!(info.display_name.contains("TH18"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_trial_game() {
        let dir = temp_game("th20tr", &["th20tr.exe", "th20tr.dat", "thbgm_tr.dat"]);
        let info = detect_game(&dir);
        assert!(info.ok);
        assert_eq!(info.version, "20");
        assert!(info.trial);
        assert_eq!(info.dat_file.as_deref(), Some("th20tr.dat"));
        assert!(info.display_name.contains("体验版"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_loose_th06() {
        let dir = temp_game("th06", &["th06.exe", "ascii.anm", "msg1.dat"]);
        let info = detect_game(&dir);
        assert!(info.ok);
        assert_eq!(info.version, "06");
        assert_eq!(info.version_arg, "6");
        assert!(info.loose);
        assert!(info.dat_file.is_none());
        assert!(!info.has_bgm);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_fighting_game() {
        let dir = temp_game("th145", &["th145.exe", "th145.dat"]);
        let info = detect_game(&dir);
        assert!(!info.ok);
        assert!(info.error.unwrap().contains("不受支持"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
