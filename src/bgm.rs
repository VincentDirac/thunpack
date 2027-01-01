use crate::event::{Event, Level};
use crate::util::hidden_command;
use regex::Regex;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug)]
pub struct BgmTrack {
    pub name: String,
    pub start_time: u32,
    pub loop_start: u32,
    pub loop_duration: u32,
    pub channels: u16,
    pub sample: u32,
    pub bits: u16,
}

/// 解析 thbgm.fmt：每条记录 52 字节，小端序。
pub fn parse_fmt(path: &Path) -> Result<Vec<BgmTrack>, String> {
    let data = std::fs::read(path).map_err(|e| format!("读取 {} 失败：{e}", path.display()))?;
    let mut tracks = Vec::new();
    for chunk in data.chunks_exact(52) {
        let name_bytes = &chunk[..16];
        let end = name_bytes.iter().position(|&b| b == 0).unwrap_or(name_bytes.len());
        let name = String::from_utf8_lossy(&name_bytes[..end]).trim().to_string();
        if name.is_empty() {
            continue;
        }
        let u32_at = |off: usize| u32::from_le_bytes([chunk[off], chunk[off + 1], chunk[off + 2], chunk[off + 3]]);
        let u16_at = |off: usize| u16::from_le_bytes([chunk[off], chunk[off + 1]]);
        tracks.push(BgmTrack {
            name,
            start_time: u32_at(16),
            loop_start: u32_at(24),
            loop_duration: u32_at(28),
            channels: u16_at(34),
            sample: u32_at(36),
            bits: u16_at(46),
        });
    }
    if tracks.is_empty() {
        return Err(format!("{} 中没有有效的曲目记录", path.display()));
    }
    Ok(tracks)
}

#[derive(Clone, Debug, Default)]
pub struct BgmResult {
    pub tracks: usize,
    pub wavs: usize,
    pub mp3s: usize,
    pub warnings: usize,
    pub cancelled: bool,
}

/// 抽取 BGM：WAV（可循环+淡出）、BgmForAll.ini、可选 MP3。
#[allow(clippy::too_many_arguments)]
pub fn extract_bgm(
    fmt_path: &Path,
    dat_path: &Path,
    bgm_dir: &Path,
    loops: u32,
    fade: f32,
    ffmpeg: Option<&Path>,
    mp3: bool,
    bitrate: &str,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Event),
) -> Result<BgmResult, String> {
    let tracks = parse_fmt(fmt_path)?;
    std::fs::create_dir_all(bgm_dir)
        .map_err(|e| format!("无法创建 BGM 输出目录 {}：{e}", bgm_dir.display()))?;
    let mp3_dir = bgm_dir.join("mp3");
    let mut mp3_possible = mp3 && ffmpeg.is_some();
    if mp3 && ffmpeg.is_none() {
        emit(Event::Log {
            level: Level::Warn,
            message: "未找到 ffmpeg，已跳过 MP3 转换（WAV 与曲目信息仍会生成）".to_string(),
        });
    }
    if mp3_possible {
        std::fs::create_dir_all(&mp3_dir).map_err(|e| format!("无法创建 {}：{e}", mp3_dir.display()))?;
    }

    let mut dat = File::open(dat_path).map_err(|e| format!("打开 {} 失败：{e}", dat_path.display()))?;
    let dat_len = dat.metadata().map(|m| m.len()).unwrap_or(0);

    let mut result = BgmResult { tracks: tracks.len(), ..Default::default() };
    let total = tracks.len();
    let mut ini = String::new();
    ini.push_str("[THBGM]\n");
    let mut dat_text = dat_path.display().to_string();
    #[cfg(windows)]
    {
        dat_text = dat_text.replace('/', "\\");
    }
    ini.push_str(&format!("PATH = {dat_text}\n"));
    ini.push_str("SAMPLE = 44100\nCHANNEL = 2\nBIT = 16\n");

    for (idx, track) in tracks.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            result.cancelled = true;
            return Ok(result);
        }
        let safe_name = sanitize_file_name(&track.name);
        let wav_path = bgm_dir.join(&safe_name);

        match write_wav(&mut dat, dat_len, track, &wav_path, loops, fade) {
            Ok(()) => result.wavs += 1,
            Err(e) => {
                result.warnings += 1;
                emit(Event::Log { level: Level::Warn, message: format!("抽取 {} 失败：{e}", track.name) });
                emit(Event::Progress { step: "bgm".into(), current: idx + 1, total });
                continue;
            }
        }

        if mp3_possible {
            let ff = ffmpeg.unwrap();
            let stem = Path::new(&safe_name).file_stem().and_then(|s| s.to_str()).unwrap_or("track");
            let mp3_path = mp3_dir.join(format!("{stem}.mp3"));
            match convert_mp3(ff, &wav_path, &mp3_path, bitrate) {
                Ok(()) => result.mp3s += 1,
                Err(e) => {
                    result.warnings += 1;
                    emit(Event::Log { level: Level::Warn, message: format!("转换 {} 为 MP3 失败：{e}", safe_name) });
                    if !Path::new(ff).exists() {
                        mp3_possible = false;
                    }
                }
            }
        }

        let s_t = track.start_time;
        let l_s = track.loop_start;
        let x1 = s_t.wrapping_add(l_s);
        let x2 = track.loop_duration.saturating_sub(l_s);
        ini.push_str(&format!(
            "BGM = {}, 0x{:X}, 0x{:X}, 0x{:X}, 0x{:X}\n",
            track.name, s_t, l_s, x1, x2
        ));
        emit(Event::Log {
            level: Level::Info,
            message: format!("BGM [{}/{}] {}", idx + 1, total, track.name),
        });
        emit(Event::Progress { step: "bgm".into(), current: idx + 1, total });
    }

    let ini_path = bgm_dir.join("BgmForAll.ini");
    std::fs::write(&ini_path, ini).map_err(|e| format!("写入 {} 失败：{e}", ini_path.display()))?;
    Ok(result)
}

fn sanitize_file_name(name: &str) -> String {
    let base = Path::new(name).file_name().and_then(|s| s.to_str()).unwrap_or(name);
    let cleaned: String = base
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '_' } else { c })
        .collect();
    if cleaned.is_empty() { "track.wav".to_string() } else { cleaned }
}

fn wav_header(data_len: u64, channels: u16, sample_rate: u32, bits: u16) -> [u8; 44] {
    let block_align = channels.saturating_mul(bits / 8);
    let byte_rate = sample_rate.saturating_mul(block_align as u32);
    let riff_size = 36u64.saturating_add(data_len).min(u32::MAX as u64) as u32;
    let data_size = data_len.min(u32::MAX as u64) as u32;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&riff_size.to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    h[32..34].copy_from_slice(&block_align.to_le_bytes());
    h[34..36].copy_from_slice(&bits.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_size.to_le_bytes());
    h
}

/// 线性淡出：与旧版 numpy 实现保持一致的截断行为。
pub fn apply_fade(loop_bytes: &[u8], channels: usize, sample_rate: u32, fade_seconds: f32) -> Vec<u8> {
    if channels == 0 || fade_seconds <= 0.0 || loop_bytes.len() < 2 {
        return Vec::new();
    }
    let fade_frames = (fade_seconds * sample_rate as f32 * channels as f32) as usize;
    let byte_len = (fade_frames.saturating_mul(2)).min(loop_bytes.len()) / 2 * 2;
    let samples = byte_len / 2;
    let frames = samples / channels;
    if frames == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(frames * channels * 2);
    for frame in 0..frames {
        let factor = if frames > 1 {
            1.0 - (frame as f32) / ((frames - 1) as f32)
        } else {
            1.0
        };
        for ch in 0..channels {
            let idx = (frame * channels + ch) * 2;
            if idx + 1 >= loop_bytes.len() {
                break;
            }
            let s = i16::from_le_bytes([loop_bytes[idx], loop_bytes[idx + 1]]);
            let v = (s as f32 * factor) as i16;
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

fn write_wav(
    dat: &mut File,
    dat_len: u64,
    track: &BgmTrack,
    out: &Path,
    loops: u32,
    fade: f32,
) -> Result<(), String> {
    let channels = track.channels.max(1) as u64;
    let sample_width = (track.bits / 8).max(1) as u64;
    let base_off = track.start_time as u64;
    let base_len = (track.loop_duration as u64).min(dat_len.saturating_sub(base_off));

    let loop_num = loops.saturating_sub(1) as u64;
    let mut loop_bytes: Vec<u8> = Vec::new();
    let mut fade_bytes: Vec<u8> = Vec::new();
    if loop_num > 0 {
        let loop_off = base_off.saturating_add(track.loop_start as u64);
        let want = (track.loop_duration.saturating_sub(track.loop_start)) as u64;
        let read_len = want.min(dat_len.saturating_sub(loop_off)) as usize;
        loop_bytes.resize(read_len, 0);
        dat.seek(SeekFrom::Start(loop_off)).map_err(|e| format!("定位 BGM 数据失败：{e}"))?;
        dat.read_exact(&mut loop_bytes).map_err(|e| format!("读取 BGM 循环段失败：{e}"))?;
        if track.bits == 16 && fade > 0.0 {
            fade_bytes = apply_fade(&loop_bytes, channels as usize, track.sample, fade);
        }
    }

    let total_data = base_len + (loop_bytes.len() as u64) * loop_num + fade_bytes.len() as u64;
    let mut file = File::create(out).map_err(|e| format!("创建 {} 失败：{e}", out.display()))?;
    file.write_all(&wav_header(total_data, track.channels.max(1), track.sample, track.bits.max(8)))
        .map_err(|e| format!("写入 WAV 头失败：{e}"))?;

    dat.seek(SeekFrom::Start(base_off)).map_err(|e| format!("定位 BGM 数据失败：{e}"))?;
    let mut limited = dat.take(base_len);
    std::io::copy(&mut limited, &mut file).map_err(|e| format!("写入 WAV 数据失败：{e}"))?;
    let _ = sample_width;
    for _ in 0..loop_num {
        file.write_all(&loop_bytes).map_err(|e| format!("写入 WAV 循环段失败：{e}"))?;
    }
    file.write_all(&fade_bytes).map_err(|e| format!("写入 WAV 淡出段失败：{e}"))?;
    file.flush().map_err(|e| format!("刷新 WAV 失败：{e}"))?;
    Ok(())
}

fn convert_mp3(ffmpeg: &Path, wav: &Path, mp3: &Path, bitrate: &str) -> Result<(), String> {
    let output = hidden_command(ffmpeg)
        .arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(wav)
        .arg("-codec:a")
        .arg("libmp3lame")
        .arg("-b:a")
        .arg(bitrate)
        .arg(mp3)
        .output()
        .map_err(|e| format!("启动 ffmpeg 失败：{e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(())
}

/// 解析 musiccmt 文本，得到 大写文件名 -> 曲名 的映射。
/// 优先使用 ♪ 行；若没有（如 TH07），退回 `No. 1 曲名` 行。
pub fn parse_musiccmt(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let re_no = Regex::new(r"^No\.?\s*\d+\s+(.+)$").unwrap();
    let mut current: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim_end_matches(['\r', '\n']).trim();
        if let Some(pos) = line.find("@bgm/") {
            let raw_name = line[pos + 5..].trim();
            let stem = raw_name.rsplit_once('.').map(|(s, _)| s).unwrap_or(raw_name);
            let key = format!("{}.WAV", stem.to_ascii_uppercase());
            current = Some(key.clone());
            map.remove(&key); // 后面出现的 ♪/No. 行才写入
            map.insert(format!("\u{0}seen:{key}"), String::new()); // 占位
            continue;
        }
        if let Some(key) = current.clone() {
            if let Some(pos) = line.find('♪') {
                let title = line[pos..].trim_start_matches('♪').trim();
                if !title.is_empty() {
                    map.insert(key, title.to_string());
                }
                continue;
            }
            if !map.contains_key(&key) {
                if let Some(caps) = re_no.captures(line) {
                    map.insert(key, caps[1].trim().to_string());
                }
            }
        }
    }
    map.retain(|k, _| !k.starts_with('\u{0}'));
    map
}

struct BfaData {
    meta: Vec<(String, String)>,
    tracks: Vec<(String, [String; 4])>,
}

fn parse_bfa_ini(text: &str) -> Result<BfaData, String> {
    let mut meta = Vec::new();
    let mut tracks = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line == "[THBGM]" || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        let value = value.trim();
        if key == "BGM" {
            let parts: Vec<&str> = value.split(',').map(|s| s.trim()).collect();
            if parts.len() >= 5 {
                tracks.push((
                    parts[0].to_string(),
                    [
                        parts[1].to_string(),
                        parts[2].to_string(),
                        parts[3].to_string(),
                        parts[4].to_string(),
                    ],
                ));
            }
        } else {
            meta.push((key.to_string(), value.to_string()));
        }
    }
    if tracks.is_empty() {
        return Err("BgmForAll.ini 中没有 BGM 记录".to_string());
    }
    Ok(BfaData { meta, tracks })
}

/// 根据 BgmForAll.ini + musiccmt.txt 生成 BgmForAll+.ini 与 BgmList.txt。
/// 返回曲目数。
pub fn build_bgm_metadata(ini_path: &Path, cmt_path: Option<&Path>, out_dir: &Path) -> Result<usize, String> {
    let ini_text = std::fs::read_to_string(ini_path)
        .map_err(|e| format!("读取 {} 失败：{e}", ini_path.display()))?;
    let bfa = parse_bfa_ini(&ini_text)?;
    let cmt_map = match cmt_path.filter(|p| p.is_file()) {
        Some(p) => {
            let raw = std::fs::read(p).map_err(|e| format!("读取 {} 失败：{e}", p.display()))?;
            parse_musiccmt(&crate::encoding::decode_text_auto(&raw))
        }
        None => HashMap::new(),
    };
    let mut special = HashMap::new();
    special.insert("TH128_08.WAV".to_string(), "プレイヤーズスコア".to_string());

    let mut plus = String::from("[THBGM]\n");
    for (k, v) in &bfa.meta {
        plus.push_str(&format!("{k} = {v}\n"));
    }
    plus.push('\n');
    let mut list_pairs: Vec<(String, String)> = Vec::new();
    for (file_name, addr) in &bfa.tracks {
        let lookup = file_name.to_ascii_uppercase();
        let display = cmt_map
            .get(&lookup)
            .cloned()
            .or_else(|| special.get(&lookup).cloned())
            .unwrap_or_else(|| file_name.clone());
        plus.push_str(&format!(
            "BGM = {}, {}, {}, {}, {}\n",
            display, addr[0], addr[1], addr[2], addr[3]
        ));
        list_pairs.push((file_name.clone(), display));
    }
    std::fs::write(out_dir.join("BgmForAll+.ini"), plus)
        .map_err(|e| format!("写入 BgmForAll+.ini 失败：{e}"))?;
    list_pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut list = String::new();
    for (file_name, display) in &list_pairs {
        list.push_str(&format!("{file_name}, {display}\n"));
    }
    std::fs::write(out_dir.join("BgmList.txt"), list)
        .map_err(|e| format!("写入 BgmList.txt 失败：{e}"))?;
    Ok(list_pairs.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fmt_records() {
        // 构造一条记录：name th10_02.wav, start=0x1000, duration=0x0013fb00, loopStart=0x3c30, loopDuration=0xe2fa00, ch=2, rate=44100, bits=16
        let mut rec = vec![0u8; 52];
        rec[..11].copy_from_slice(b"th10_02.wav");
        rec[16..20].copy_from_slice(&0x1000u32.to_le_bytes());
        rec[20..24].copy_from_slice(&0x0013fb00u32.to_le_bytes());
        rec[24..28].copy_from_slice(&0x3c30u32.to_le_bytes());
        rec[28..32].copy_from_slice(&0xe2fa00u32.to_le_bytes());
        rec[34..36].copy_from_slice(&2u16.to_le_bytes());
        rec[36..40].copy_from_slice(&44100u32.to_le_bytes());
        rec[46..48].copy_from_slice(&16u16.to_le_bytes());
        let path = std::env::temp_dir().join(format!("thtk-fmt-{}.bin", std::process::id()));
        std::fs::write(&path, rec).unwrap();
        let tracks = parse_fmt(&path).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].name, "th10_02.wav");
        assert_eq!(tracks[0].start_time, 0x1000);
        assert_eq!(tracks[0].loop_start, 0x3c30);
        assert_eq!(tracks[0].channels, 2);
        assert_eq!(tracks[0].sample, 44100);
        assert_eq!(tracks[0].bits, 16);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn fade_reaches_zero_and_keeps_channels() {
        // 3 帧立体声：每帧 1000
        let mut bytes = Vec::new();
        for _ in 0..6 {
            bytes.extend_from_slice(&1000i16.to_le_bytes());
        }
        let faded = apply_fade(&bytes, 2, 2, 0.75); // fade_frames=0.75*2*2=3 samples?? -> min len
        assert_eq!(faded.len() % 4, 0);
        assert!(faded.len() <= bytes.len());
        // 取帧数 = min(3, 6)/2 = 1 帧 → 2 个样本
        let first = i16::from_le_bytes([faded[0], faded[1]]);
        assert_eq!(first, 1000);
        // 更长淡出时最后一帧应接近 0
        let faded = apply_fade(&bytes, 2, 100, 0.02); // fade_frames = 0.02*100*2 = 4 样本 → 2 帧
        let last = i16::from_le_bytes([faded[6], faded[7]]);
        assert_eq!(last, 0);
    }

    #[test]
    fn parses_musiccmt_variants() {
        let text = "#\r\n@bgm/th18_01\r\n♪虹の架かる幻想郷\r\n　说明\r\n@bgm/th18_02.wav\r\nNo. 2 曲名二\r\n";
        let map = parse_musiccmt(text);
        assert_eq!(map.get("TH18_01.WAV").map(String::as_str), Some("虹の架かる幻想郷"));
        assert_eq!(map.get("TH18_02.WAV").map(String::as_str), Some("曲名二"));
        let th07 = "No.1 妖々夢\r\n@bgm/th07_01.mid\r\n妖々夢　〜 Snow\r\n";
        let map = parse_musiccmt(th07);
        assert!(map.is_empty()); // No.1 在 @bgm 之前，不归属任何曲目
        let th07b = "@bgm/th07_01.mid\r\nNo. 1 妖々夢　〜 Snow\r\n";
        assert_eq!(parse_musiccmt(th07b).get("TH07_01.WAV").map(String::as_str), Some("妖々夢　〜 Snow"));
    }

    #[test]
    fn builds_metadata() {
        let dir = std::env::temp_dir().join(format!("thtk-bfa-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ini = dir.join("BgmForAll.ini");
        std::fs::write(
            &ini,
            "[THBGM]\nPATH = D:\\Touhou\\th18\\thbgm.dat\nSAMPLE = 44100\nCHANNEL = 2\nBIT = 16\nBGM = th18_02.wav, 0x1000, 0x0, 0x1000, 0xFB1300\nBGM = th18_01.wav, 0xFB2300, 0x3C00, 0xFB5F00, 0xE2FA00\n",
        )
        .unwrap();
        let cmt = dir.join("musiccmt.txt");
        std::fs::write(&cmt, "@bgm/th18_01\n♪虹の架かる幻想郷\n@bgm/th18_02\n♪あの賑やかな市場\n").unwrap();
        let n = build_bgm_metadata(&ini, Some(&cmt), &dir).unwrap();
        assert_eq!(n, 2);
        let plus = std::fs::read_to_string(dir.join("BgmForAll+.ini")).unwrap();
        assert!(plus.contains("BGM = あの賑やかな市場, 0x1000"));
        let list = std::fs::read_to_string(dir.join("BgmList.txt")).unwrap();
        let lines: Vec<&str> = list.lines().collect();
        assert_eq!(lines[0], "th18_01.wav, 虹の架かる幻想郷");
        assert_eq!(lines[1], "th18_02.wav, あの賑やかな市場");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
