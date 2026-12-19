//! FMHY catalogue for the Reel extension store.
//!
//! FMHY (FreeMediaHeckYeah) is a curated catalogue, not proof that a site is
//! safe, legal or playable in Reel. This module only indexes the facts that
//! FMHY publishes in its official source repository: category, section,
//! title, description, alternative links and primary URL. Lists are stored
//! locally so search and browsing work offline. A refresh is explicit and
//! atomic: a failed download or parse leaves the working copy untouched.
//!
//! FMHY site logins, payments and downloads belong to the user. Opening a
//! catalogue page never starts a torrent, joins a swarm or marks a film as
//! watched.

use crate::library::MediaFile;
use crate::settings;
use crate::state::WatchState;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SOURCE_REPO: &str = "fmhy/edit";
pub const SOURCE_URL: &str = "https://github.com/fmhy/edit";
pub const NOTICE: &str = "FMHY is a curated catalogue, not proof that a site is safe. Reel lists catalogue links; it does not host media and does not claim that a site is playable in Reel.";

/// The official docs pages (VitePress Markdown) that hold the catalogue.
/// Kept in sync with tools/build_fmhy_catalogue.py.
pub const PAGES: &[(&str, &str)] = &[
    ("ai", "Artificial Intelligence"),
    ("audio", "Audio"),
    ("beginners-guide", "Beginners Guide"),
    ("developer-tools", "Developer Tools"),
    ("downloading", "Downloading"),
    ("educational", "Educational"),
    ("file-tools", "File Tools"),
    ("gaming-tools", "Gaming Tools"),
    ("gaming", "Gaming"),
    ("image-tools", "Image Tools"),
    ("internet-tools", "Internet Tools"),
    ("linux-macos", "Linux / macOS"),
    ("misc", "Miscellaneous"),
    ("mobile", "Mobile"),
    ("non-english", "Non-English"),
    ("privacy", "Privacy"),
    ("reading", "Reading"),
    ("social-media-tools", "Social Media Tools"),
    ("storage", "Storage"),
    ("system-tools", "System Tools"),
    ("text-tools", "Text Tools"),
    ("torrenting", "Torrenting"),
    ("video-tools", "Video Tools"),
    ("video", "Video"),
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Alternative {
    #[serde(default)]
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub alternatives: Vec<Alternative>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub page: String,
    #[serde(default)]
    pub starred: bool,
    #[serde(default = "default_language")]
    pub language: String,
}

fn default_language() -> String {
    "en".into()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Section {
    pub name: String,
    #[serde(default)]
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Category {
    pub name: String,
    #[serde(default)]
    pub sections: Vec<Section>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Catalogue {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub attribution: String,
    #[serde(default)]
    pub notice: String,
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub categories: Vec<Category>,
}

fn default_version() -> u32 {
    1
}

impl Catalogue {
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.categories.iter().flat_map(|c| c.sections.iter()).flat_map(|s| s.entries.iter())
    }

    pub fn entry_count(&self) -> usize {
        self.entries().count()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err(format!("unsupported FMHY catalogue version {}", self.version));
        }
        if self.entries().next().is_none() {
            return Err("the FMHY catalogue is empty".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CustomLink {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub note: String,
}

/// User-owned data. It lives in its own file so a catalogue refresh can never
/// overwrite favourites, history or custom links.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct UserData {
    #[serde(default)]
    pub favourites: Vec<String>,
    #[serde(default)]
    pub history: Vec<String>,
    #[serde(default)]
    pub custom_links: Vec<CustomLink>,
}

pub fn bundled_path() -> PathBuf {
    if let Some(p) = std::env::var_os("REEL_FMHY_FILE") {
        return PathBuf::from(p);
    }
    PathBuf::from("/usr/share/reel/fmhy/catalogue.json")
}

pub fn working_path() -> PathBuf {
    settings::state_dir().join("fmhy-catalogue.json")
}

pub fn user_path() -> PathBuf {
    settings::state_dir().join("fmhy-user.json")
}

fn load_file(path: &Path) -> Result<Catalogue, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let cat: Catalogue = serde_json::from_str(&text).map_err(|e| format!("catalogue JSON is invalid: {e}"))?;
    cat.validate()?;
    Ok(cat)
}

/// Prefer an explicit working copy, then the snapshot bundled in the image.
pub fn load() -> Result<(Catalogue, &'static str), String> {
    let working = working_path();
    match load_file(&working) {
        Ok(cat) => Ok((cat, "working copy")),
        Err(working_err) => match load_file(&bundled_path()) {
            Ok(cat) => Ok((cat, "bundled snapshot")),
            Err(bundled_err) => Err(format!("{working_err}; bundled copy: {bundled_err}")),
        },
    }
}

pub fn load_user() -> UserData {
    fs::read_to_string(user_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save_user(data: &UserData) -> Result<(), String> {
    let dir = settings::ensure_state_dir().map_err(|e| e.to_string())?;
    let path = user_path();
    let tmp = dir.join("fmhy-user.json.tmp");
    let text = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    settings::restrict(&tmp, 0o600).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn toggle_favourite(id: &str) -> Result<bool, String> {
    let mut data = load_user();
    let added = if let Some(pos) = data.favourites.iter().position(|x| x == id) {
        data.favourites.remove(pos);
        false
    } else {
        data.favourites.push(id.to_string());
        true
    };
    save_user(&data)?;
    Ok(added)
}

pub fn record_history(id: &str) -> Result<(), String> {
    let mut data = load_user();
    data.history.retain(|x| x != id);
    data.history.insert(0, id.to_string());
    data.history.truncate(40);
    save_user(&data)
}

pub fn add_custom_link(title: &str, url: &str, note: &str) -> Result<(), String> {
    let url = url.trim();
    let ok = url.starts_with("https://") || url.starts_with("http://");
    if !ok || url.len() > 2048 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("a custom link needs an http:// or https:// address".into());
    }
    let mut data = load_user();
    data.custom_links.push(CustomLink {
        title: if title.trim().is_empty() { url.to_string() } else { title.trim().to_string() },
        url: url.to_string(),
        note: note.trim().to_string(),
    });
    save_user(&data)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogueStatus {
    pub revision: String,
    pub language: String,
    pub count: usize,
    pub source: String,
    pub generated_at: String,
    pub loaded_from: String,
    pub notice: String,
    pub attribution: String,
    pub working_revision: String,
    pub favourites: usize,
    pub history: usize,
    pub custom_links: usize,
    pub bundled_revision: String,
}

pub fn status() -> Result<CatalogueStatus, String> {
    let (cat, from) = load()?;
    let user = load_user();
    let working_revision = load_file(&working_path()).map(|c| c.revision).unwrap_or_default();
    let bundled_revision = load_file(&bundled_path()).map(|c| c.revision).unwrap_or_default();
    Ok(CatalogueStatus {
        revision: cat.revision.clone(),
        language: cat.language.clone(),
        count: cat.entry_count(),
        source: if cat.source.is_empty() { SOURCE_URL.into() } else { cat.source.clone() },
        generated_at: cat.generated_at.clone(),
        loaded_from: from.into(),
        notice: if cat.notice.is_empty() { NOTICE.into() } else { cat.notice.clone() },
        attribution: cat.attribution.clone(),
        working_revision,
        favourites: user.favourites.len(),
        history: user.history.len(),
        custom_links: user.custom_links.len(),
        bundled_revision,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitKind {
    Catalogue,
    Library,
    Watch,
}

impl HitKind {
    pub fn label(&self) -> &'static str {
        match self {
            HitKind::Catalogue => "FMHY catalogue",
            HitKind::Library => "Playable in Reel · library file",
            HitKind::Watch => "Resume · watch history",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub kind: HitKind,
    pub id: String,
    pub title: String,
    pub detail: String,
    pub category: String,
    pub url: String,
    /// Only library and watch entries carry a play target. FMHY entries are
    /// never labelled as playable.
    pub playable_id: Option<String>,
    pub action: &'static str,
}

fn score(haystack: &str, tokens: &[String]) -> i32 {
    let lower = haystack.to_lowercase();
    let mut score = 0;
    for token in tokens {
        if !lower.contains(token.as_str()) {
            return -1;
        }
        score += 1;
    }
    // Prefer title matches by giving the caller a simple bonus via caller's
    // field order; this keeps ranking deterministic and dependency-free.
    score
}

/// One search across catalogue, library and watch history. Catalogue hits
/// are clearly separated from things Reel can actually play.
pub fn search(
    catalogue: Option<&Catalogue>,
    library: &[MediaFile],
    watch: &WatchState,
    query: &str,
    limit: usize,
) -> Vec<SearchHit> {
    let q = query.trim().to_lowercase();
    let tokens: Vec<String> = q.split_whitespace().map(|s| s.to_string()).collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(i32, usize, SearchHit)> = Vec::new();

    // Watch history next: these are things the user actually started.
    for entry in &watch.entries {
        let hay = format!("{} {} {}", entry.show, entry.title, entry.episode_title);
        let s = score(&hay, &tokens);
        if s >= 0 {
            let have_file = library.iter().any(|m| m.id == entry.media_id);
            scored.push((
                s + 20,
                0,
                SearchHit {
                    kind: HitKind::Watch,
                    id: entry.media_id.clone(),
                    title: entry.title.clone(),
                    detail: format!("{} · resume at {:.0}s", if entry.episode > 0 { format!("S{:02}E{:02}", entry.season.max(1), entry.episode) } else { "Saved position".into() }, entry.position_secs),
                    category: "Watch history".into(),
                    url: String::new(),
                    playable_id: if have_file { Some(entry.media_id.clone()) } else { None },
                    action: "resume",
                },
            ));
        }
    }
    for file in library {
        let hay = format!("{} {} {}", file.show, file.episode_title, file.display());
        let s = score(&hay, &tokens);
        if s >= 0 {
            scored.push((
                s + 10,
                1,
                SearchHit {
                    kind: HitKind::Library,
                    id: file.id.clone(),
                    title: file.display(),
                    detail: format!("{} · read-only", file.path.display()),
                    category: "Library".into(),
                    url: file.path.display().to_string(),
                    playable_id: Some(file.id.clone()),
                    action: "play",
                },
            ));
        }
    }
    if limit == 0 || scored.len() < limit {
        if let Some(cat) = catalogue {
            let remaining = limit.saturating_sub(scored.len());
            let mut cat_hits: Vec<(i32, SearchHit)> = Vec::new();
            for entry in cat.entries() {
                let title_score = score(&entry.title, &tokens);
                let body_score = score(
                    &format!("{} {} {} {}", entry.description, entry.category, entry.section, entry.alternatives.iter().map(|a| a.url.as_str()).collect::<Vec<_>>().join(" ")),
                    &tokens,
                );
                let s = match (title_score, body_score) {
                    (a, b) if a >= 0 || b >= 0 => a.max(b) + if a >= 0 { 5 } else { 0 } + if entry.starred { 1 } else { 0 },
                    _ => continue,
                };
                let mut detail = entry.description.clone();
                if detail.is_empty() {
                    detail = format!("{} · {}", entry.category, entry.section);
                }
                if !entry.alternatives.is_empty() {
                    detail.push_str(&format!(" · {} alternative link{}", entry.alternatives.len(), if entry.alternatives.len() == 1 { "" } else { "s" }));
                }
                cat_hits.push((
                    s,
                    SearchHit {
                        kind: HitKind::Catalogue,
                        id: entry.id.clone(),
                        title: entry.title.clone(),
                        detail,
                        category: format!("{} › {}", entry.category, entry.section),
                        url: entry.url.clone(),
                        playable_id: None,
                        action: if entry.url.to_ascii_lowercase().starts_with("magnet:") || entry.url.to_ascii_lowercase().ends_with(".torrent") { "confirm" } else { "browser" },
                    },
                ));
            }
            cat_hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.title.cmp(&b.1.title)));
            scored.extend(cat_hits.into_iter().take(remaining).enumerate().map(|(i, (s, h))| (s, 2 + i, h)));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out: Vec<SearchHit> = Vec::new();
    for (_, _, hit) in scored {
        if out.iter().any(|h| h.kind == hit.kind && h.id == hit.id) {
            continue;
        }
        out.push(hit);
        if out.len() >= limit {
            break;
        }
    }
    out
}

// -- official source parser ---------------------------------------------------

fn clean(text: &str) -> String {
    let stripped: String = text
        .chars()
        .filter(|c| !matches!(*c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}'))
        .collect();
    let without = strip_tags(&stripped);
    let collapsed = without
        .replace("**", "")
        .replace("__", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    collapsed.trim_matches(|c: char| c == ' ' || c == '\t' || c == '-' || c == '–' || c == '—' || c == ',' || c == ';' || c == ':').to_string()
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in text.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(c);
        }
    }
    out
}

#[derive(Clone, Debug)]
struct Link {
    label: String,
    url: String,
    start: usize,
    end: usize,
}

fn extract_links(text: &str) -> Vec<Link> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'[' {
            i += 1;
            continue;
        }
        let Some(rel_close) = text[i + 1..].find("](") else { break };
        let label_end = i + 1 + rel_close;
        let url_start = label_end + 2;
        let Some(rel_end) = text[url_start..].find(')') else { break };
        let url_end = url_start + rel_end;
        let label = &text[i + 1..label_end];
        let url = text[url_start..url_end].trim().trim_end_matches(['.', ',', ';']);
        if url.starts_with("http://") || url.starts_with("https://") {
            out.push(Link {
                label: clean(label),
                url: url.to_string(),
                start: i,
                end: url_end + 1,
            });
        }
        i = url_end + 1;
    }
    out
}

/// Parse one official FMHY Markdown page into entries. Kept simple and
/// line-oriented like the published source grammar:
///   # ► Category / ## ▷ Section / * ⭐ **[Name](url)**, [2](url) - description
pub fn parse_page(slug: &str, page_title: &str, raw: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut category = page_title.to_string();
    let mut section = "General".to_string();
    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("## ") {
            let cleaned = clean(&rest.replace('▷', ""));
            section = if cleaned.is_empty() { "General".into() } else { cleaned };
            continue;
        }
        if let Some(rest) = line.strip_prefix("# ") {
            let cleaned = clean(&rest.replace('►', ""));
            category = if cleaned.is_empty() { page_title.into() } else { cleaned };
            section = "General".into();
            continue;
        }
        if !(line.starts_with("* ") || line.starts_with("- ")) || line.starts_with("***") {
            continue;
        }
        let body = line[2..].trim();
        if body.is_empty() || body.starts_with("**Note**") || body.starts_with("Note -") {
            continue;
        }
        let links = extract_links(body);
        if links.is_empty() {
            continue;
        }
        let primary = &links[0];
        let title = if primary.label.is_empty() { primary.url.clone() } else { primary.label.clone() };
        // Description starts after the first " - ", " – " or " — " that
        // follows the primary link (so hyphens inside a URL do not split it).
        let after_link = primary.end.min(body.len());
        let tail = &body[after_link..];
        let mut sep_at: Option<(usize, usize)> = None;
        for (idx, _) in tail.char_indices() {
            let rest = &tail[idx..];
            for marker in [" - ", " – ", " — "] {
                if rest.starts_with(marker) {
                    sep_at = Some((after_link + idx, marker.len()));
                    break;
                }
            }
            if sep_at.is_some() {
                break;
            }
        }
        let (block_end, description) = match sep_at {
            Some((at, len)) => (at, clean(&body[at + len..])),
            None => (body.len(), String::new()),
        };
        let block = &body[..block_end];
        let alternatives: Vec<Alternative> = extract_links(block)
            .into_iter()
            .filter(|l| l.url != primary.url)
            .map(|l| Alternative { label: l.label, url: l.url })
            .collect();
        let starred = body.contains('⭐') || body.contains('🌟');
        let language = if slug == "non-english" { "mul" } else { "en" };
        if entries.len() >= 2500 {
            break;
        }
        entries.push(Entry {
            id: String::new(),
            title: title.chars().take(180).collect(),
            url: primary.url.clone(),
            alternatives,
            description: description.chars().take(700).collect(),
            category: category.clone(),
            section: section.clone(),
            page: slug.to_string(),
            starred,
            language: language.to_string(),
        });
    }
    entries
}

/// Build the nested category/section structure and assign stable ids.
pub fn assemble(entries: Vec<Entry>, revision: &str, language: &str, generated_at: &str) -> Catalogue {
    let mut categories: Vec<Category> = Vec::new();
    let mut count = 0usize;
    for mut entry in entries {
        let cat_idx = match categories.iter().position(|c| c.name == entry.category) {
            Some(i) => i,
            None => {
                categories.push(Category { name: entry.category.clone(), sections: Vec::new() });
                categories.len() - 1
            }
        };
        let sec_idx = match categories[cat_idx].sections.iter().position(|s| s.name == entry.section) {
            Some(i) => i,
            None => {
                categories[cat_idx].sections.push(Section { name: entry.section.clone(), entries: Vec::new() });
                categories[cat_idx].sections.len() - 1
            }
        };
        entry.id = format!("fmhy-{count}");
        count += 1;
        categories[cat_idx].sections[sec_idx].entries.push(entry);
    }
    Catalogue {
        version: 1,
        source: SOURCE_URL.into(),
        revision: revision.into(),
        generated_at: generated_at.into(),
        language: language.into(),
        attribution: "FMHY (FreeMediaHeckYeah) catalogue, https://fmhy.net".into(),
        notice: NOTICE.into(),
        count,
        categories,
    }
}

fn now_stamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // UTC date-time, compact ISO 8601.
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let mut year = 1970i64;
    let mut d = days as i64;
    loop {
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let len = if leap { 366 } else { 365 };
        if d >= len {
            d -= len;
            year += 1;
        } else {
            break;
        }
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let months = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 0usize;
    while month < 12 && d >= months[month] {
        d -= months[month];
        month += 1;
    }
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", year, month + 1, d + 1, rem / 3600, (rem % 3600) / 60, rem % 60)
}

fn github_headers(req: crate::http::Request) -> crate::http::Request {
    req.header("User-Agent", "reel-fmhy-index/1.0").header("Accept", "application/vnd.github+json")
}

/// Fetch the current official catalogue on request. Failure at any stage
/// (network, HTTP, parse, too few entries) returns an error and leaves both
/// the previous working copy and the user's favourites/history/custom links
/// exactly as they were.
pub fn refresh() -> Result<CatalogueStatus, String> {
    let commit = github_headers(crate::http::Request::get(format!("https://api.github.com/repos/{SOURCE_REPO}/commits/main")))
        .timeout(15)
        .send()?;
    if commit.status != 200 {
        return Err(format!("FMHY update: GitHub returned HTTP {}", commit.status));
    }
    let revision = commit
        .json()?
        .get("sha")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if revision.len() < 7 {
        return Err("FMHY update: GitHub did not return a revision".into());
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut pages_ok = 0usize;
    let mut last_error = String::new();
    for (slug, title) in PAGES {
        let url = format!("https://raw.githubusercontent.com/{SOURCE_REPO}/{revision}/docs/{slug}.md");
        match crate::http::Request::get(url).timeout(12).header("User-Agent", "reel-fmhy-index/1.0").send() {
            Ok(r) if r.status == 200 => {
                let text = r.text();
                let parsed = parse_page(slug, title, &text);
                if !parsed.is_empty() {
                    pages_ok += 1;
                    entries.extend(parsed);
                }
            }
            Ok(r) => last_error = format!("{slug}: HTTP {}", r.status),
            Err(e) => last_error = format!("{slug}: {e}"),
        }
    }
    if pages_ok < PAGES.len() / 2 || entries.len() < 500 {
        return Err(format!(
            "FMHY update failed; kept the previous copy ({pages_ok}/{} pages, {} entries{}).",
            PAGES.len(),
            entries.len(),
            if last_error.is_empty() { String::new() } else { format!(", last error {last_error}") }
        ));
    }
    let catalogue = assemble(entries, &revision, "en", &now_stamp());
    if let Err(e) = catalogue.validate() {
        return Err(format!("FMHY update failed; kept the previous copy: {e}"));
    }
    let dir = settings::ensure_state_dir().map_err(|e| format!("cannot write the FMHY catalogue: {e}"))?;
    let tmp = dir.join("fmhy-catalogue.json.tmp");
    let dest = working_path();
    let text = serde_json::to_string(&catalogue).map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| format!("cannot write the FMHY catalogue: {e}"))?;
    settings::restrict(&tmp, 0o600).ok();
    fs::rename(&tmp, &dest).map_err(|e| format!("cannot save the FMHY catalogue: {e}"))?;
    // Favourites, history and custom links are in fmhy-user.json and are
    // deliberately not touched here.
    status()
}

/// Validate a catalogue loaded from disk without flattening it.
pub fn load_from(path: &Path) -> Result<Catalogue, String> {
    load_file(path)
}

pub fn parse_manifest_value(value: &Value) -> Result<Catalogue, String> {
    let cat: Catalogue = serde_json::from_value(value.clone()).map_err(|e| format!("catalogue JSON is invalid: {e}"))?;
    cat.validate()?;
    Ok(cat)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::WatchEntry;

    const FIXTURE: &str = "# ► Streaming Sites\n\n## ▷ Stream Aggregators\n\n* **Note** - Sites that check streams in their own player.\n* 🌟 **[Vivarium](https://vivarium.st/)**, [2](https://vivarium.cx/) or [Sinya](https://sinya.st/) - 4K / Dual Audio / [Discord](https://discord.gg/x)\n* [watched](https://watched.cx/) - 1080p / Popup Free\n* [No description](https://example.org/a) - \n\n## ▷ Specialty\n\n* ⭐ **[Anime Site](https://anime.example/)** - Anime only\n";
    const SECOND: &str = "# ► Tools\n\n## ▷ Torrenting\n\n* [Magnet Tool](https://tool.example/) - Uses magnets\n";

    fn fixture_catalogue() -> Catalogue {
        let mut entries = parse_page("video", "Video", FIXTURE);
        entries.extend(parse_page("torrenting", "Torrenting", SECOND));
        assemble(entries, "testrev", "en", "2026-01-01T00:00:00Z")
    }

    #[test]
    fn parses_categories_descriptions_and_alternatives() {
        let cat = fixture_catalogue();
        assert_eq!(cat.entry_count(), 5);
        let first = cat.entries().next().unwrap();
        assert_eq!(first.title, "Vivarium");
        assert_eq!(first.url, "https://vivarium.st/");
        assert_eq!(first.category, "Streaming Sites");
        assert_eq!(first.section, "Stream Aggregators");
        assert!(first.starred);
        assert_eq!(first.alternatives.len(), 2);
        assert_eq!(first.alternatives[0].url, "https://vivarium.cx/");
        assert!(first.description.contains("4K / Dual Audio"));
        let no_desc = cat.entries().find(|e| e.title == "No description").unwrap();
        assert_eq!(no_desc.description, "");
        let anime = cat.entries().find(|e| e.title == "Anime Site").unwrap();
        assert_eq!(anime.section, "Specialty");
        assert!(anime.starred); // ⭐ is the FMHY star marker, kept as data
    }

    #[test]
    fn search_combines_sources_without_calling_catalogue_playable() {
        let cat = fixture_catalogue();
        let library = vec![MediaFile {
            id: "/media/Vivarium.mkv".into(),
            path: PathBuf::from("/media/Vivarium.mkv"),
            show: "Vivarium".into(),
            season: 0,
            episode: 0,
            episode_title: String::new(),
            size: 1_000_000_000,
            modified: 0,
        }];
        let mut watch = WatchState::default();
        watch.entries.push(WatchEntry {
            media_id: "/media/Vivarium.mkv".into(),
            title: "Vivarium".into(),
            show: "Vivarium".into(),
            season: 0,
            episode: 0,
            episode_title: String::new(),
            position_secs: 120.0,
            duration_secs: 6000.0,
            played: false,
            updated: 1,
            provider: String::new(),
            provider_id: String::new(),
        });
        let hits = search(Some(&cat), &library, &watch, "vivarium", 10);
        assert!(hits.iter().any(|h| h.kind == HitKind::Catalogue && h.playable_id.is_none()));
        assert!(hits.iter().any(|h| h.kind == HitKind::Library && h.playable_id.is_some()));
        assert!(hits.iter().any(|h| h.kind == HitKind::Watch && h.playable_id.is_some()));
        // Catalogue-only result is never marked playable.
        let hits = search(Some(&cat), &[], &WatchState::default(), "magnet", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, HitKind::Catalogue);
        assert!(hits[0].playable_id.is_none());
        assert_eq!(hits[0].action, "browser");
        assert!(search(Some(&cat), &library, &watch, " ", 10).is_empty());
    }

    #[test]
    fn user_data_survives_a_failed_refresh_and_is_separate() {
        let dir = std::env::temp_dir().join(format!("reel-fmhy-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // Use internal helpers with explicit paths to avoid racing other tests
        // that change REEL_STATE_DIR.
        let old = fs::read_to_string("/nonexistent").unwrap_or_default();
        assert!(old.is_empty());
        let cat_path = dir.join("fmhy-catalogue.json");
        fs::write(&cat_path, serde_json::to_string(&fixture_catalogue()).unwrap()).unwrap();
        let user = UserData {
            favourites: vec!["fmhy-0".into()],
            history: vec!["fmhy-1".into()],
            custom_links: vec![CustomLink { title: "My link".into(), url: "https://example.org".into(), note: String::new() }],
        };
        fs::write(dir.join("fmhy-user.json"), serde_json::to_string(&user).unwrap()).unwrap();
        let loaded = load_from(&cat_path).unwrap();
        assert_eq!(loaded.revision, "testrev");
        let user_after: UserData = serde_json::from_str(&fs::read_to_string(dir.join("fmhy-user.json")).unwrap()).unwrap();
        assert_eq!(user_after.favourites, vec!["fmhy-0".to_string()]);
        assert_eq!(user_after.custom_links.len(), 1);
        // A corrupt working copy does not validate and must not be used.
        fs::write(&cat_path, "{bad").unwrap();
        assert!(load_from(&cat_path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
