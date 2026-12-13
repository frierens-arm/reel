//! Find video files on disks and shares that Reel mounts read-only.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "webm", "avi", "mov", "ts", "m2ts", "mts", "flv", "wmv", "mpg", "mpeg",
    "ogv", "3gp", "vob", "divx", "m2v",
];

#[derive(Clone, Debug, PartialEq)]
pub struct MediaFile {
    pub id: String,
    pub path: PathBuf,
    pub show: String,
    pub season: u32,
    pub episode: u32,
    pub episode_title: String,
    pub size: u64,
    pub modified: u64,
}

impl MediaFile {
    pub fn display(&self) -> String {
        if self.episode > 0 {
            if self.episode_title.is_empty() {
                format!("{} · S{:02}E{:02}", self.show, self.season.max(1), self.episode)
            } else {
                format!("{} · S{:02}E{:02} · {}", self.show, self.season.max(1), self.episode, self.episode_title)
            }
        } else {
            self.show.clone()
        }
    }

    pub fn subtitle(&self) -> String {
        self.path.display().to_string()
    }
}

pub fn media_dirs() -> Vec<PathBuf> {
    if let Some(raw) = std::env::var_os("REEL_MEDIA_DIRS") {
        return std::env::split_paths(&raw).filter(|p| p.is_dir()).collect();
    }
    let mut dirs = Vec::new();
    for candidate in ["/media", "/run/media", "/mnt"] {
        let p = Path::new(candidate);
        if p.is_dir() {
            dirs.push(p.to_path_buf());
        }
    }
    if dirs.is_empty() {
        if let Some(home) = std::env::var_os("HOME") {
            let videos = PathBuf::from(home).join("Videos");
            if videos.is_dir() {
                dirs.push(videos);
            }
        }
    }
    dirs
}

pub fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Walk at most `depth` levels. Hidden directories and Reel's own state are
/// skipped. The walk never writes anything.
pub fn scan(dirs: &[PathBuf]) -> Vec<MediaFile> {
    let mut files = Vec::new();
    for dir in dirs {
        walk(dir, 0, 4, &mut files);
        if files.len() > 20000 {
            break;
        }
    }
    files.sort_by(|a, b| {
        (a.show.to_lowercase(), a.season, a.episode, a.path.clone())
            .cmp(&(b.show.to_lowercase(), b.season, b.episode, b.path.clone()))
    });
    files
}

fn walk(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<MediaFile>) {
    if depth > max_depth {
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "reel-state" || name == "System Volume Information" {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_dir() {
            walk(&path, depth + 1, max_depth, out);
        } else if meta.is_file() && is_video(&path) && meta.len() > 8 * 1024 * 1024 {
            let (show, season, episode, episode_title) = parse_name(&name, dir);
            out.push(MediaFile {
                id: path.display().to_string(),
                path: path.clone(),
                show,
                season,
                episode,
                episode_title,
                size: meta.len(),
                modified: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            });
        }
    }
}

/// Parse a file name into show, season, episode and episode title.
/// Handles `S01E02`, `1x02`, and anime absolute numbering.
pub fn parse_name(name: &str, parent: &Path) -> (String, u32, u32, String) {
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name).to_string();
    let lower = stem.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut season = 0u32;
    let mut episode = 0u32;
    let mut mark: Option<(usize, usize)> = None;

    // S01E02
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b's' && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let s0 = i + 1;
            let mut j = s0;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > s0 && j - s0 <= 2 && j < bytes.len() && bytes[j] == b'e' {
                let e0 = j + 1;
                let mut k = e0;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > e0 && k - e0 <= 4 {
                    season = lower[s0..j].parse().unwrap_or(0);
                    episode = lower[e0..k].parse().unwrap_or(0);
                    mark = Some((i, k));
                    break;
                }
            }
        }
        i += 1;
    }

    // 1x02
    if episode == 0 {
        let mut x = 0;
        while x < bytes.len() {
            if bytes[x] == b'x' {
                let mut a = x;
                while a > 0 && bytes[a - 1].is_ascii_digit() {
                    a -= 1;
                }
                let mut b = x + 1;
                while b < bytes.len() && bytes[b].is_ascii_digit() {
                    b += 1;
                }
                if a < x && b > x + 1 && x - a <= 2 && b - x - 1 <= 3 {
                    season = lower[a..x].parse().unwrap_or(1);
                    episode = lower[x + 1..b].parse().unwrap_or(0);
                    mark = Some((a, b));
                    break;
                }
            }
            x += 1;
        }
    }

    // Anime absolute numbering, for example `[Group] Show - 12 [1080p]`.
    if episode == 0 {
        let mut pos = 0usize;
        for word in stem.split_whitespace() {
            let start = stem[pos..].find(word).map(|p| p + pos).unwrap_or(pos);
            let end = start + word.len();
            pos = end;
            if word.contains('[') || word.contains(']') || word.contains('(') || word.contains(')') {
                continue;
            }
            let trimmed = word.trim_matches(|c: char| !c.is_ascii_digit());
            if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if trimmed.len() > 4 {
                continue;
            }
            let value: u32 = trimmed.parse().unwrap_or(0);
            if value == 0 || matches!(value, 360 | 480 | 576 | 720 | 1080 | 2160 | 4320) {
                continue;
            }
            if (1900..=2100).contains(&value) {
                continue;
            }
            episode = value;
            mark = Some((start, end));
            break;
        }
    }

    let (mut show, mut rest) = match mark {
        Some((a, b)) => (clean_title(&stem[..a]), clean_title(&stem[b..])),
        None => (clean_title(&stem), String::new()),
    };
    if let (Some(open), Some(close)) = (rest.find('['), rest.find(']')) {
        if close > open {
            rest.replace_range(open..=close, " ");
        }
    }
    rest = rest.trim_matches(|c: char| matches!(c, '-' | '[' | ']' | '(' | ')' | ' ')).to_string();
    if show.is_empty() {
        show = clean_title(&stem);
        if show.is_empty() {
            show = stem.clone();
        }
        if episode == 0 {
            if let Some(parent_name) = parent.file_name() {
                let p = parent_name.to_string_lossy();
                if p.len() > 2 && !p.chars().all(|c| c.is_ascii_digit()) {
                    show = clean_title(&p);
                }
            }
        }
    }
    if season == 0 {
        let p = parent.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if let Some(rest) = p.strip_prefix("season ") {
            season = rest.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
        }
    }
    (show, season, episode, rest)
}

fn clean_title(raw: &str) -> String {
    let mut s = raw.to_string();
    // Drop bracket groups such as [Group] and [1080p].
    loop {
        let open = s.find('[');
        let close = s.find(']');
        match (open, close) {
            (Some(a), Some(b)) if b > a => {
                s.replace_range(a..=b, " ");
            }
            _ => break,
        }
    }
    s = s.replace(['.', '_'], " ");
    for marker in [
        "1080p", "720p", "2160p", "480p", "WEB-DL", "WEBRip", "WEBRip", "BluRay", "BDRip",
        "x264", "x265", "HEVC", "AAC", "DDP", "HDR",
    ] {
        s = s.replace(marker, " ");
        s = s.replace(&marker.to_ascii_lowercase(), " ");
    }
    let mut words: Vec<&str> = s.split_whitespace().collect();
    if words.len() > 1 {
        if let Some(last) = words.last() {
            if last.len() == 4 && last.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(year) = last.parse::<u32>() {
                    if (1900..=2100).contains(&year) {
                        words.pop();
                    }
                }
            }
        }
    }
    let joined = words.join(" ");
    joined
        .trim_matches(|c: char| matches!(c, '-' | '[' | ']' | '(' | ')' | ' ' | '.' | '_'))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn parses_standard_episode() {
        let p = PathBuf::from("/media/x");
        let (show, s, e, _) = parse_name("The.Show.S02E03.1080p.mkv", &p);
        assert_eq!(show, "The Show");
        assert_eq!((s, e), (2, 3));
    }

    #[test]
    fn parses_x_form() {
        let (show, s, e, _) = parse_name("Dark 1x05 Pilot.mp4", &PathBuf::from("/media"));
        assert_eq!(show, "Dark");
        assert_eq!((s, e), (1, 5));
    }

    #[test]
    fn parses_anime_absolute() {
        let (show, _, e, _) = parse_name("[Group] Frieren - 12 [1080p].mkv", &PathBuf::from("/media"));
        assert_eq!(e, 12);
        assert!(show.contains("Frieren") || show.contains("Group"));
    }

    #[test]
    fn ignores_non_video() {
        assert!(!is_video(Path::new("readme.txt")));
        assert!(is_video(Path::new("movie.MKV")));
    }
}
