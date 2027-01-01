use serde::Serialize;
use std::path::{Path, PathBuf};

const THANM: &[u8] = include_bytes!("../thtk/thanm.exe");
const THDAT: &[u8] = include_bytes!("../thtk/thdat.exe");
const THMSG: &[u8] = include_bytes!("../thtk/thmsg.exe");
const THECL: &[u8] = include_bytes!("../thtk/thecl.exe");

#[derive(Clone, Debug, Serialize)]
pub struct Tools {
    pub thdat: String,
    pub thanm: String,
    pub thmsg: String,
    pub thecl: String,
    /// 可选的第三方 thdat-nc（Renko6626/thdat-nc，解 TH06 原典/新典的 PKGL 归档）
    pub thdat_nc: Option<String>,
    /// "内置 thtk" 或自定义目录
    pub source: String,
}

impl Tools {
    pub fn thdat(&self) -> &Path { Path::new(&self.thdat) }
    pub fn thanm(&self) -> &Path { Path::new(&self.thanm) }
    pub fn thmsg(&self) -> &Path { Path::new(&self.thmsg) }
    pub fn thecl(&self) -> &Path { Path::new(&self.thecl) }
    pub fn thdat_nc(&self) -> Option<&Path> { self.thdat_nc.as_deref().map(Path::new) }
}

/// 解析 thtk 工具：
/// 1. 配置里的工具目录
/// 2. 程序目录下的 thtk/（源码仓库布局）
/// 3. 内置于可执行文件的 thtk（释放到本地缓存目录）
pub fn resolve_tools(tools_dir: &str, thdat_nc_path: &str, exe_dir: &Path) -> Result<Tools, String> {
    let configured = tools_dir.trim();
    let mut tools = if !configured.is_empty() {
        let dir = PathBuf::from(configured);
        tools_from_dir(&dir, &format!("自定义目录 {}", dir.display()))?
    } else {
        let repo_dir = exe_dir.join("thtk");
        if repo_dir.join("thanm.exe").is_file() && repo_dir.join("thdat.exe").is_file() {
            tools_from_dir(&repo_dir, &format!("程序目录 {}", repo_dir.display()))?
        } else {
            extract_embedded_tools()?
        }
    };
    let configured_nc = thdat_nc_path.trim();
    if !configured_nc.is_empty() {
        let p = PathBuf::from(configured_nc);
        if p.is_file() {
            tools.thdat_nc = Some(p.display().to_string());
        }
    }
    if tools.thdat_nc.is_none() {
        let mut search_dirs = vec![exe_dir.to_path_buf(), exe_dir.join("thtk")];
        if let Some(parent) = Path::new(&tools.thdat).parent() {
            search_dirs.push(parent.to_path_buf());
        }
        if let Some(nc) = find_thdat_nc(&search_dirs) {
            tools.thdat_nc = Some(nc.display().to_string());
        }
    }
    Ok(tools)
}

/// 自动查找可选的 thdat-nc（Renko6626/thdat-nc）：程序目录、thtk 工具目录、PATH。
fn find_thdat_nc(dirs: &[PathBuf]) -> Option<PathBuf> {
    let names = [
        "thdat-nc.exe",
        "thdat-nc-win.exe",
        "thdat-pkgl.exe",
        "thdat-nc",
        "thdat-nc-win",
        "thdat-pkgl",
    ];
    for dir in dirs {
        for name in names {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn find_tool(dir: &Path, name: &str) -> Option<PathBuf> {
    for cand in [format!("{name}.exe"), name.to_string()] {
        let p = dir.join(&cand);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn tools_from_dir(dir: &Path, source: &str) -> Result<Tools, String> {
    let mut missing = Vec::new();
    let mut get = |name: &str| match find_tool(dir, name) {
        Some(p) => p,
        None => {
            missing.push(format!("{name}.exe"));
            PathBuf::new()
        }
    };
    let thdat = get("thdat");
    let thanm = get("thanm");
    let thmsg = get("thmsg");
    let thecl = get("thecl");
    if !missing.is_empty() {
        return Err(format!(
            "thtk 工具目录 {} 缺少：{}（需要 thanm.exe / thdat.exe / thmsg.exe / thecl.exe）",
            dir.display(),
            missing.join("、")
        ));
    }
    Ok(Tools {
        thdat: thdat.display().to_string(),
        thanm: thanm.display().to_string(),
        thmsg: thmsg.display().to_string(),
        thecl: thecl.display().to_string(),
        thdat_nc: None,
        source: source.to_string(),
    })
}

fn tools_cache_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("thunpack").join("tools");
    }
    std::env::temp_dir().join("thunpack-tools")
}

fn extract_embedded_tools() -> Result<Tools, String> {
    let dir = tools_cache_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("无法创建内置工具目录 {}：{e}", dir.display()))?;
    let files: [(&str, &[u8]); 4] = [
        ("thdat.exe", THDAT),
        ("thanm.exe", THANM),
        ("thmsg.exe", THMSG),
        ("thecl.exe", THECL),
    ];
    for (name, data) in files {
        let target = dir.join(name);
        let up_to_date = target
            .metadata()
            .map(|m| m.len() == data.len() as u64)
            .unwrap_or(false);
        if !up_to_date {
            std::fs::write(&target, data)
                .map_err(|e| format!("释放内置工具 {} 失败：{e}", target.display()))?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
        }
    }
    tools_from_dir(&dir, "内置 thtk")
}

/// 解析 ffmpeg：配置路径 > 程序目录 ffmpeg.exe > PATH。
pub fn resolve_ffmpeg(configured: &str, exe_dir: &Path) -> Option<PathBuf> {
    let configured = configured.trim();
    if !configured.is_empty() {
        let p = PathBuf::from(configured);
        if p.is_file() {
            return Some(p);
        }
    }
    let local = exe_dir.join("ffmpeg.exe");
    if local.is_file() {
        return Some(local);
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in ["ffmpeg.exe", "ffmpeg"] {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_thdat_nc_variants_in_search_dirs() {
        let dir = std::env::temp_dir().join(format!("thunpack-tools-nc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(find_thdat_nc(&[dir.clone()]).is_none());
        let exe = dir.join("thdat-nc-win.exe");
        std::fs::write(&exe, b"").unwrap();
        assert_eq!(find_thdat_nc(&[dir.clone()]), Some(exe));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
