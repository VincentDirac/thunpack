use encoding_rs::{SHIFT_JIS, UTF_16BE, UTF_16LE};
use std::path::Path;

/// 按 UTF-8 → BOM UTF-16 → Shift-JIS 的顺序解码文本。
pub fn decode_text_auto(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (cow, _, _) = UTF_16LE.decode(&bytes[2..]);
        return cow.into_owned();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (cow, _, _) = UTF_16BE.decode(&bytes[2..]);
        return cow.into_owned();
    }
    let (cow, _, _) = SHIFT_JIS.decode(bytes);
    cow.into_owned()
}

/// 若文件不是合法 UTF-8，则按 Shift-JIS 转码并写回 UTF-8。
/// 返回 Some(true) 表示已转换，Some(false) 表示本来就是 UTF-8，None 表示读取失败。
pub fn convert_file_to_utf8(path: &Path) -> Result<bool, String> {
    let raw = std::fs::read(path).map_err(|e| format!("读取 {} 失败：{e}", path.display()))?;
    if raw.is_empty() || std::str::from_utf8(&raw).is_ok() {
        return Ok(false);
    }
    let text = decode_text_auto(&raw);
    std::fs::write(path, text.as_bytes()).map_err(|e| format!("写入 {} 失败：{e}", path.display()))?;
    Ok(true)
}

pub fn is_text_extension(path: &Path) -> bool {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "txt" | "md" | "csv" | "tsv" | "json" | "xml" | "html" | "pl")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8_and_sjis() {
        assert_eq!(decode_text_auto("你好".as_bytes()), "你好");
        // "東方" in Shift-JIS
        let sjis = [0x93, 0x8C, 0x95, 0xFB];
        assert_eq!(decode_text_auto(&sjis), "東方");
    }

    #[test]
    fn converts_file_in_place() {
        let dir = std::env::temp_dir().join(format!("thtk-unpack-enc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sjis_path = dir.join("sjis.txt");
        std::fs::write(&sjis_path, [0x93, 0x8C, 0x95, 0xFB]).unwrap();
        assert_eq!(convert_file_to_utf8(&sjis_path).unwrap(), true);
        assert_eq!(std::fs::read_to_string(&sjis_path).unwrap(), "東方");
        assert_eq!(convert_file_to_utf8(&sjis_path).unwrap(), false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
