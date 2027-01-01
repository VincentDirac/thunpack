use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Steps {
    /// 解包 thXX.dat 数据包。关闭后只能处理散装文件（如 TH06）。
    pub dat: bool,
    /// 解包 ANM 动画图片（PNG）。
    pub anm: bool,
    /// 解包 MSG 对话文本。
    pub msg: bool,
    /// 解包 ECL 脚本。
    pub ecl: bool,
    /// 将输出文本从 Shift-JIS 转为 UTF-8。
    pub encoding: bool,
    /// 抽取 BGM（WAV + BgmForAll）。
    pub bgm: bool,
    /// 生成 THBWiki 对话 wikitext。
    pub dialogue: bool,
    /// 运行前清空输出目录下的生成子目录。
    pub clean_before: bool,
}

impl Default for Steps {
    fn default() -> Self {
        Self {
            dat: true,
            anm: true,
            msg: true,
            ecl: true,
            encoding: true,
            bgm: true,
            dialogue: true,
            clean_before: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BgmOptions {
    /// 循环播放次数（含首尾各一遍）。2 表示原曲 + 一遍循环 + 淡出。
    pub loops: u32,
    /// 淡出时长（秒）。
    pub fade: f32,
    /// 同时用 ffmpeg 转 MP3。
    pub mp3: bool,
    /// MP3 码率，例如 320k / 192k。
    pub mp3_bitrate: String,
}

impl Default for BgmOptions {
    fn default() -> Self {
        Self { loops: 2, fade: 3.0, mp3: false, mp3_bitrate: "320k".to_string() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// 上一次选择的游戏目录。
    pub game_dir: String,
    /// 输出根目录；留空则使用 `<exe 所在目录>/output`。
    pub output_dir: String,
    /// 自定义 thtk 工具目录；留空则依次尝试 `<exe>/thtk` 与内置工具。
    pub tools_dir: String,
    /// 自定义 ffmpeg.exe 路径；留空则在 PATH 中查找。
    pub ffmpeg_path: String,
    /// 自定义 thdat-nc.exe 路径（可选，TH06 原典/新典 PKGL 归档后端）；留空则自动查找。
    pub thdat_nc_path: String,
    pub steps: Steps,
    pub bgm: BgmOptions,
    /// 最近使用过的游戏目录。
    pub recent_games: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            game_dir: String::new(),
            output_dir: String::new(),
            tools_dir: String::new(),
            ffmpeg_path: String::new(),
            thdat_nc_path: String::new(),
            steps: Steps::default(),
            bgm: BgmOptions::default(),
            recent_games: Vec::new(),
        }
    }
}

impl Config {
    /// 读取配置；文件不存在或损坏时回退到默认配置。
    pub fn load(path: &Path) -> Self {
        let mut cfg = match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str::<Config>(&text).unwrap_or_default(),
            Err(_) => Config::default(),
        };
        cfg.normalize();
        cfg
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("无法创建配置目录 {}: {e}", parent.display()))?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| format!("序列化配置失败: {e}"))?;
        std::fs::write(path, text).map_err(|e| format!("写入配置 {} 失败: {e}", path.display()))
    }

    pub fn normalize(&mut self) {
        self.game_dir = clean_path_text(&self.game_dir);
        self.output_dir = clean_path_text(&self.output_dir);
        self.tools_dir = clean_path_text(&self.tools_dir);
        self.ffmpeg_path = clean_path_text(&self.ffmpeg_path);
        self.thdat_nc_path = clean_path_text(&self.thdat_nc_path);
        self.bgm.loops = self.bgm.loops.clamp(1, 10);
        if !self.bgm.fade.is_finite() {
            self.bgm.fade = 3.0;
        }
        self.bgm.fade = self.bgm.fade.clamp(0.0, 30.0);
        if self.bgm.mp3_bitrate.trim().is_empty() {
            self.bgm.mp3_bitrate = "320k".to_string();
        } else {
            self.bgm.mp3_bitrate = self.bgm.mp3_bitrate.trim().to_string();
        }
        // 去重并保留最近 8 个
        let mut seen = Vec::new();
        for item in std::mem::take(&mut self.recent_games) {
            let cleaned = clean_path_text(&item);
            if cleaned.is_empty() || seen.iter().any(|x: &String| x.eq_ignore_ascii_case(&cleaned)) {
                continue;
            }
            seen.push(cleaned);
            if seen.len() >= 8 {
                break;
            }
        }
        self.recent_games = seen;
    }

    /// 实际使用的输出目录。
    pub fn effective_output_dir(&self, exe_dir: &Path) -> PathBuf {
        if self.output_dir.is_empty() {
            exe_dir.join("output")
        } else {
            PathBuf::from(&self.output_dir)
        }
    }

    pub fn push_recent(&mut self, game_dir: &str) {
        let dir = clean_path_text(game_dir);
        if dir.is_empty() {
            return;
        }
        self.recent_games.retain(|x| !x.eq_ignore_ascii_case(&dir));
        self.recent_games.insert(0, dir);
        self.recent_games.truncate(8);
    }
}

fn clean_path_text(s: &str) -> String {
    let trimmed = s.trim();
    // 资源管理器“复制文件地址”会带引号
    trimmed.trim_matches('"').trim().to_string()
}

/// 配置文件的存放位置：优先程序目录（便携），目录不可写时退回 %APPDATA%。
pub fn pick_config_path(exe_dir: &Path) -> PathBuf {
    if let Ok(over) = std::env::var("THUNPACK_CONFIG") {
        let over = over.trim().trim_matches('"');
        if !over.is_empty() {
            return PathBuf::from(over);
        }
    }
    let portable = exe_dir.join("thunpack.toml");
    if portable.exists() || dir_is_writable(exe_dir) {
        return portable;
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("thunpack").join("config.toml");
    }
    portable
}

fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".thunpack-write-test-{}", std::process::id()));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip() {
        let dir = std::env::temp_dir().join(format!("thunpack-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("thunpack.toml");
        let mut cfg = Config::default();
        cfg.game_dir = "  \"D:\\Touhou\\th18\"  ".into();
        cfg.bgm.loops = 99;
        cfg.normalize();
        assert_eq!(cfg.game_dir, "D:\\Touhou\\th18");
        assert_eq!(cfg.bgm.loops, 10);
        cfg.push_recent("D:\\Touhou\\th18");
        cfg.push_recent("D:\\Touhou\\th18");
        cfg.push_recent("D:\\Touhou\\th10");
        assert_eq!(cfg.recent_games.len(), 2);
        assert_eq!(cfg.recent_games[0], "D:\\Touhou\\th10");
        cfg.save(&path).unwrap();
        let loaded = Config::load(&path);
        assert_eq!(loaded, cfg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_config_falls_back() {
        let dir = std::env::temp_dir().join(format!("thunpack-test-broken-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("c.toml");
        std::fs::write(&path, "not = [valid").unwrap();
        assert_eq!(Config::load(&path), Config::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
