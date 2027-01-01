use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// 创建不会弹出额外控制台窗口的子进程命令。
pub fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 在系统文件管理器中打开目录或选中文件。
pub fn open_in_explorer(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("路径不存在：{}", path.display()));
    }
    #[cfg(windows)]
    {
        let target = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        // 去掉 \\?\ 前缀，explorer 不认
        let text = target.display().to_string();
        let text = text.strip_prefix(r"\\?\").unwrap_or(&text).to_string();
        let status = Command::new("explorer.exe")
            .arg(&text)
            .status()
            .map_err(|e| format!("无法启动资源管理器：{e}"))?;
        // explorer.exe 即使成功也常返回 1，不据此判错
        let _ = status;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .status()
            .map_err(|e| format!("无法打开：{e}"))?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(path)
            .status()
            .map_err(|e| format!("无法打开：{e}"))?;
        Ok(())
    }
}

/// 用默认浏览器打开 URL。
pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).status();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).status();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).status();
    }
}
