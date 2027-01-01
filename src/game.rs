use regex::Regex;
use serde::Serialize;
use std::collections::BTreeMap;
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
    /// 数据包文件名列表（可为单包、TH06 多包集合或 PKGL 归档）。
    pub dat_files: Vec<String>,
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
            dat_files: Vec::new(),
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

    let re = Regex::new(r"(?i)^th(\d{2,3})(tr|nc|c)?$").unwrap();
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
            let trial = caps
                .get(2)
                .map(|m| m.as_str().eq_ignore_ascii_case("tr"))
                .unwrap_or(false);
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
    let mut notes = Vec::new();
    let dat_files = if ver_num == 6 {
        let (files, archive_notes) = detect_th06_archives(&dir, &stem);
        notes.extend(archive_notes);
        files
    } else {
        let dat_name = format!("{stem}.dat");
        if dir.join(&dat_name).is_file() { vec![dat_name] } else { Vec::new() }
    };
    let loose = dat_files.is_empty();
    let bgm_dat = if trial { "thbgm_tr.dat" } else { "thbgm.dat" };
    let has_bgm = dir.join(bgm_dat).is_file();
    let edition = if trial { "体验版" } else { "正式版" };
    let display_name = format!("东方{title} · TH{version} · {edition}");

    if loose {
        if ver_num == 6 {
            notes.push(
                "未找到 TH06 数据包（th06_*.DAT / th06c_*.DAT / 单包），将直接读取游戏目录中的散装 anm / msg / ecl 文件"
                    .to_string(),
            );
        } else {
            notes.push(format!(
                "未找到 {stem}.dat，将直接读取游戏目录中的散装 anm / msg / ecl 文件"
            ));
        }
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
        dat_files,
        loose,
        has_bgm,
        notes,
    }
}

#[derive(Default)]
struct Th06Scan {
    singles: Vec<String>,
    collections: BTreeMap<String, Vec<String>>,
    tagged: BTreeMap<String, Vec<String>>,
}

impl Th06Scan {
    fn is_empty(&self) -> bool {
        self.singles.is_empty() && self.collections.is_empty() && self.tagged.is_empty()
    }
}

/// 扫描目录中 TH06 系的 DAT 归档：
/// - 单包：th06.dat / th06c.dat / th06tr.dat / th06nc.dat
/// - 下划线集合：th06_CM.DAT、th06c_CM.DAT 等
/// - 无下划线标签包（PKGL）：th06CM.dat 等
fn scan_th06_dir(dir: &Path) -> Th06Scan {
    let mut scan = Th06Scan::default();
    let Ok(rd) = std::fs::read_dir(dir) else { return scan };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if !ext.eq_ignore_ascii_case("dat") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
        let lower = stem.to_ascii_lowercase();
        let Some(rest) = lower.strip_prefix("th06") else { continue };
        if rest.is_empty() || matches!(rest, "c" | "tr" | "nc") {
            scan.singles.push(file_name(&path));
        } else if rest.starts_with('_') {
            scan.collections.entry("th06_".to_string()).or_default().push(file_name(&path));
        } else if rest.starts_with("c_") {
            scan.collections.entry("th06c_".to_string()).or_default().push(file_name(&path));
        } else if matches!(rest, "cm" | "ed" | "fn" | "in" | "md" | "st" | "tl") {
            scan.tagged.entry("th06".to_string()).or_default().push(file_name(&path));
        } else if let Some(tag) = rest.strip_prefix('c') {
            if matches!(tag, "cm" | "ed" | "fn" | "in" | "md" | "st" | "tl") {
                scan.tagged.entry("th06c".to_string()).or_default().push(file_name(&path));
            }
        }
    }
    scan.singles.sort_by_key(|s| s.to_ascii_lowercase());
    for v in scan.collections.values_mut() {
        v.sort_by_key(|s| s.to_ascii_lowercase());
    }
    for v in scan.tagged.values_mut() {
        v.sort_by_key(|s| s.to_ascii_lowercase());
    }
    scan
}

fn detect_th06_archives(dir: &Path, exe_stem: &str) -> (Vec<String>, Vec<String>) {
    let mut scan = scan_th06_dir(dir);
    let mut prefix = "";
    if scan.is_empty() {
        let data_dir = dir.join("data");
        if data_dir.is_dir() {
            let data_scan = scan_th06_dir(&data_dir);
            if !data_scan.is_empty() {
                scan = data_scan;
                prefix = "data/";
            }
        }
    }
    choose_th06_archives(&scan, exe_stem, prefix)
}

fn choose_th06_archives(
    scan: &Th06Scan,
    exe_stem: &str,
    prefix: &str,
) -> (Vec<String>, Vec<String>) {
    let exe = exe_stem.to_ascii_lowercase();
    let with_prefix = |names: &[String]| -> Vec<String> {
        names.iter().map(|n| format!("{prefix}{n}")).collect()
    };
    let mut notes = Vec::new();

    // 同名单包优先
    let single_name = format!("{exe}.dat");
    if let Some(single) = scan.singles.iter().find(|n| n.eq_ignore_ascii_case(&single_name)) {
        return (with_prefix(std::slice::from_ref(single)), notes);
    }

    // th06_*.DAT / th06c_*.DAT 集合
    let preferred = if exe.starts_with("th06c") { "th06c_" } else { "th06_" };
    let other = if preferred == "th06_" { "th06c_" } else { "th06_" };
    if let Some(files) = scan.collections.get(preferred).filter(|v| !v.is_empty()) {
        if scan.collections.get(other).is_some_and(|v| !v.is_empty()) {
            notes.push(format!(
                "检测到多组 TH06 数据包，已选用 {preferred}*.DAT 集合（{} 个）",
                files.len()
            ));
        }
        return (with_prefix(files), notes);
    }
    if let Some(files) = scan.collections.get(other).filter(|v| !v.is_empty()) {
        notes.push(format!("使用 {other}*.DAT 数据包集合（{} 个）", files.len()));
        return (with_prefix(files), notes);
    }

    // 其他单包（如 exe 为 th06c 但只有 th06.dat）
    if !scan.singles.is_empty() {
        notes.push(format!("使用单包 {}", scan.singles[0]));
        return (with_prefix(std::slice::from_ref(&scan.singles[0])), notes);
    }

    // 无下划线标签包（PKGL）：TH06 原典/新典
    let preferred_key = if exe.starts_with("th06c") { "th06c" } else { "th06" };
    let other_key = if preferred_key == "th06" { "th06c" } else { "th06" };
    let tagged = scan
        .tagged
        .get(preferred_key)
        .filter(|v| !v.is_empty())
        .or_else(|| scan.tagged.get(other_key).filter(|v| !v.is_empty()));
    if let Some(files) = tagged {
        notes.push(format!(
            "检测到 PKGL 数据包（TH06 原典/新典，{} 个）：需要第三方工具 thdat-nc（github.com/Renko6626/thdat-nc）解包；也可改用 th06nc-extractor",
            files.len()
        ));
        return (with_prefix(files), notes);
    }
    (Vec::new(), notes)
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
            let path = dir.join(f);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(path, b"x").unwrap();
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
        assert_eq!(info.dat_files, vec!["th18.dat"]);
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
        assert_eq!(info.dat_files, vec!["th20tr.dat"]);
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
        assert!(info.dat_files.is_empty());
        assert!(!info.has_bgm);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_th06_dat_collections() {
        let dir = temp_game(
            "th06-sets",
            &[
                "th06.exe",
                "th06c.exe",
                "th06_TL.DAT",
                "th06_CM.DAT",
                "th06c_CM.DAT",
                "th06c_TL.DAT",
            ],
        );
        let info = detect_game(&dir);
        assert!(info.ok, "{:?}", info.error);
        assert_eq!(info.version_arg, "6");
        assert!(!info.loose);
        assert_eq!(info.dat_files, vec!["th06_CM.DAT", "th06_TL.DAT"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_th06c_exe_and_falls_back_to_c_collection() {
        let dir = temp_game(
            "th06c-sets",
            &["th06c.exe", "th06c_CM.DAT", "th06c_ST.DAT"],
        );
        let info = detect_game(&dir);
        assert!(info.ok, "{:?}", info.error);
        assert_eq!(info.exe_name, "th06c.exe");
        assert_eq!(info.dat_files, vec!["th06c_CM.DAT", "th06c_ST.DAT"]);

        let fallback = temp_game("th06-fallback", &["th06.exe", "th06c_CM.DAT"]);
        let info = detect_game(&fallback);
        assert!(info.ok);
        assert_eq!(info.dat_files, vec!["th06c_CM.DAT"]);
        assert!(info.notes.iter().any(|n| n.contains("th06c_")));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&fallback);
    }

    #[test]
    fn detects_th06_single_archive() {
        let dir = temp_game("th06-single", &["th06.exe", "th06.dat"]);
        let info = detect_game(&dir);
        assert!(info.ok);
        assert!(!info.loose);
        assert_eq!(info.dat_files, vec!["th06.dat"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_th06nc_data_archives() {
        let dir = temp_game(
            "th06nc-data",
            &[
                "th06nc.exe",
                "data/th06TL.dat",
                "data/th06CM.dat",
                "data/th06MD.dat",
            ],
        );
        let info = detect_game(&dir);
        assert!(info.ok, "{:?}", info.error);
        assert!(!info.loose);
        assert_eq!(
            info.dat_files,
            vec!["data/th06CM.dat", "data/th06MD.dat", "data/th06TL.dat"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_flat_handoff_directory_with_marker() {
        let dir = temp_game(
            "th06c-handoff",
            &["th06c.exe", "th06_01.anm", "msg1.dat", "ecldata1.ecl"],
        );
        let info = detect_game(&dir);
        assert!(info.ok, "{:?}", info.error);
        assert!(info.loose);
        assert!(info.dat_files.is_empty());
        assert_eq!(info.exe_name, "th06c.exe");

        let dir = temp_game("th06nc-handoff", &["th06nc.exe", "th06_01.anm", "msg1.dat"]);
        let info = detect_game(&dir);
        assert!(info.ok, "{:?}", info.error);
        assert!(info.loose);
        assert!(info.dat_files.is_empty());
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
