use crate::encoding::decode_text_auto;
use crate::event::{Event, Level};
use regex::Regex;
use std::path::Path;

/// 版本号 → 作品中文名（用于 BGM 模板）。
pub fn music_name_for(version_arg: &str) -> Option<&'static str> {
    let n: u32 = version_arg.trim().parse().ok()?;
    Some(match n {
        6 => "红魔乡",
        7 => "妖妖梦",
        8 => "永夜抄",
        9 => "花映塚",
        10 => "风神录",
        11 => "地灵殿",
        12 => "星莲船",
        13 => "神灵庙",
        14 => "辉针城",
        15 => "绀珠传",
        16 => "天空璋",
        17 => "鬼形兽",
        18 => "虹龙洞",
        19 => "兽王园",
        20 => "锦上京",
        _ => return None,
    })
}

/// 处理 msg 目录下的所有文本，生成对话 wikitext 到 dialogue 目录。
/// 返回生成的文件数。
pub fn process_dialogue_files(
    version_arg: &str,
    msg_dir: &Path,
    dialogue_dir: &Path,
    emit: &mut dyn FnMut(Event),
) -> Result<usize, String> {
    let mut sink = |level: Level, message: String| emit(Event::Log { level, message });
    let Some(music_name) = music_name_for(version_arg) else {
        sink(
            Level::Warn,
            format!("TH{version_arg} 没有对应的作品音乐模板，跳过对话生成"),
        );
        return Ok(0);
    };
    if !msg_dir.is_dir() {
        return Ok(0);
    }
    std::fs::create_dir_all(dialogue_dir)
        .map_err(|e| format!("无法创建对话输出目录 {}：{e}", dialogue_dir.display()))?;

    let mut files: Vec<_> = std::fs::read_dir(msg_dir)
        .map_err(|e| format!("无法读取 {}：{e}", msg_dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort_by_key(|p| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase());

    let mut count = 0usize;
    for path in files {
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else { continue };
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".txt") {
            continue;
        }
        if lower == ".gitignore"
            || lower.contains("staff")
            || lower.contains("vs")
            || lower.contains("end")
            || lower.contains("output")
        {
            continue;
        }
        let Some(number) = first_number(name) else {
            sink(Level::Info, format!("跳过无编号的对话文件：{name}"));
            continue;
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                sink(Level::Warn, format!("读取 {name} 失败：{e}"));
                continue;
            }
        };
        let text = decode_text_auto(&bytes);
        let output = convert_msg(&text, number, music_name);
        let out_path = dialogue_dir.join(format!("{name}_output.txt"));
        match std::fs::write(&out_path, output) {
            Ok(()) => count += 1,
            Err(e) => sink(Level::Warn, format!("写入 {} 失败：{e}", out_path.display())),
        }
    }
    Ok(count)
}

fn first_number(name: &str) -> Option<u32> {
    let digits: String = name.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { None } else { digits.parse().ok() }
}

fn char_label(player: Option<bool>) -> &'static str {
    match player {
        Some(true) => "自机",
        _ => "敌机",
    }
}

fn flush_dialogue(lines: &mut Vec<String>, dialogue: &mut Vec<String>, player: Option<bool>) {
    if dialogue.is_empty() {
        return;
    }
    lines.push(format!("char\n{}", char_label(player)));
    lines.push("ja".to_string());
    lines.push(dialogue.join("\n"));
    lines.push("zh".to_string());
    lines.push(String::new());
    dialogue.clear();
}

fn push_bgm(lines: &mut Vec<String>, music_name: &str, index: u32) {
    lines.push("bgm".to_string());
    lines.push("ja".to_string());
    lines.push(format!("BGM: {{{{{music_name}音乐名|2|{index}}}}}"));
    lines.push("zh".to_string());
    lines.push(format!("BGM: {{{{{music_name}音乐名|1|{index}}}}}"));
}

/// 把 thmsg 输出的一个文本文件转成 wikitext。
pub fn convert_msg(content: &str, file_number: u32, music_name: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    push_bgm(&mut lines, music_name, file_number * 2);

    let re_entry = Regex::new(r"^entry\s+(\d+)").unwrap();
    let re_bgm = Regex::new(r"(^|[^0-9])19([^0-9]|$)").unwrap();

    let mut dialogue: Vec<String> = Vec::new();
    let mut player: Option<bool> = None;

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(caps) = re_entry.captures(line) {
            let entry: u32 = caps[1].parse().unwrap_or(0);
            if entry == 1 {
                lines.push("status".to_string());
                lines.push("关底BOSS战".to_string());
                lines.push("status".to_string());
                lines.push("[[敌机]] 被击败".to_string());
            }
            continue;
        }
        // 角色标记：7 / 7;... 为自机，8 / 8;... 为敌机
        if line == "7" || line.starts_with("7;") {
            flush_dialogue(&mut lines, &mut dialogue, player);
            player = Some(true);
            continue;
        }
        if line == "8" || line.starts_with("8;") {
            flush_dialogue(&mut lines, &mut dialogue, player);
            player = Some(false);
            continue;
        }
        // 对话文本：TH12+ 为 17;文本，TH10/11 为 16;文本，TH06-09 为 3;x;y;文本
        if let Some(text) = line.strip_prefix("17;").or_else(|| line.strip_prefix("16;")) {
            dialogue.push(text.to_string());
            continue;
        }
        if let Some(rest) = line.strip_prefix("3;") {
            dialogue.push(strip_dialogue_params(rest));
            continue;
        }
        // BGM 切换（代号 19）
        if re_bgm.is_match(line) {
            flush_dialogue(&mut lines, &mut dialogue, player);
            push_bgm(&mut lines, music_name, file_number * 2 + 1);
            continue;
        }
        // 其他指令行：结束当前对话块
        flush_dialogue(&mut lines, &mut dialogue, player);
    }
    flush_dialogue(&mut lines, &mut dialogue, player);
    lines.join("\n")
}

/// TH06-09 的对话行为 `3;x;y;文本`，去掉前两个参数。
fn strip_dialogue_params(rest: &str) -> String {
    let mut parts = rest.splitn(3, ';');
    let a = parts.next().unwrap_or("");
    let b = parts.next();
    let c = parts.next();
    match (b, c) {
        (Some(b), Some(c)) if a.chars().all(|ch| ch.is_ascii_digit()) && b.chars().all(|ch| ch.is_ascii_digit()) => {
            c.to_string()
        }
        _ => rest.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_th12_style() {
        let content = "entry 1 (256)\n@0\n\t10;0\n\t3\n@4\n\t13;7\n\t7\n@34\n\t17;あの飛行物体、速いわ！\n\t17;二行目\n@38\n\t11;600\n\t19\n\t17;次の台詞\n\t11;600\n";
        let out = convert_msg(content, 1, "星莲船");
        let expected = [
            "bgm",
            "ja",
            "BGM: {{星莲船音乐名|2|2}}",
            "zh",
            "BGM: {{星莲船音乐名|1|2}}",
            "status",
            "关底BOSS战",
            "status",
            "[[敌机]] 被击败",
            "char",
            "自机",
            "ja",
            "あの飛行物体、速いわ！\n二行目",
            "zh",
            "",
            "bgm",
            "ja",
            "BGM: {{星莲船音乐名|2|3}}",
            "zh",
            "BGM: {{星莲船音乐名|1|3}}",
            "char",
            "自机",
            "ja",
            "次の台詞",
            "zh",
            "",
        ]
        .join("\n");
        assert_eq!(out, expected);
    }

    #[test]
    fn converts_old_style_th06() {
        let content = "entry 0\n@60\n\t3;0;0;久々のお仕事だわ。\n\t4;300\n";
        let out = convert_msg(content, 1, "红魔乡");
        assert!(out.contains("char\n敌机"));
        assert!(out.contains("久々のお仕事だわ。"));
        assert!(!out.contains("0;0;"));
    }

    #[test]
    fn enemy_marker_sets_enemy() {
        let content = "@4\n\t7\n\t17;player line\n\t8;0\n\t17;enemy line\n\t11;600\n";
        let out = convert_msg(content, 2, "虹龙洞");
        assert!(out.contains("char\n自机\nja\nplayer line"));
        assert!(out.contains("char\n敌机\nja\nenemy line"));
    }
}
