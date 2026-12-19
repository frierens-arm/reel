#!/usr/bin/env python3
"""Build a Reel index from the official FMHY published source.

Source: https://github.com/fmhy/edit (VitePress Markdown under docs/).
The index keeps only catalogue facts: category, section, title, primary URL,
alternative links, description, star mark, page and language. It never copies
articles, images or site content.

Usage:
  tools/build_fmhy_catalogue.py [--ref REF] [--out PATH] [--offline-src DIR]
"""
import argparse
import datetime
import json
import pathlib
import re
import sys
import urllib.request

REPO = "fmhy/edit"
API = "https://api.github.com"
RAW = "https://raw.githubusercontent.com"
PAGES = [
    ("ai.md", "Artificial Intelligence"), ("audio.md", "Audio"),
    ("beginners-guide.md", "Beginners Guide"), ("developer-tools.md", "Developer Tools"),
    ("downloading.md", "Downloading"), ("educational.md", "Educational"),
    ("file-tools.md", "File Tools"), ("gaming-tools.md", "Gaming Tools"),
    ("gaming.md", "Gaming"), ("image-tools.md", "Image Tools"),
    ("internet-tools.md", "Internet Tools"), ("linux-macos.md", "Linux / macOS"),
    ("misc.md", "Miscellaneous"), ("mobile.md", "Mobile"),
    ("non-english.md", "Non-English"), ("privacy.md", "Privacy"),
    ("reading.md", "Reading"), ("social-media-tools.md", "Social Media Tools"),
    ("storage.md", "Storage"), ("system-tools.md", "System Tools"),
    ("text-tools.md", "Text Tools"), ("torrenting.md", "Torrenting"),
    ("video-tools.md", "Video Tools"), ("video.md", "Video"),
]
ZERO_WIDTH = dict.fromkeys(map(ord, "\u200b\u200c\u200d\u2060\ufeff"), None)
LINK_RE = re.compile(r"\[([^\]]+)\]\((https?://[^)\s]+)\)")
BOLD_LINK_RE = re.compile(r"\*\*\[([^\]]+)\]\((https?://[^)\s]+)\)\*\*")
STAR_RE = re.compile(r"[⭐🌟☆]")


def get(url, timeout=30):
    req = urllib.request.Request(url, headers={"User-Agent": "reel-fmhy-index/1.0"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def clean(text):
    text = text.translate(ZERO_WIDTH)
    text = re.sub(r"<[^>]+>", "", text)
    text = text.replace("**", "").replace("__", "")
    text = re.sub(r"\s+", " ", text)
    return text.strip(" \t-–—,;:")


def parse_page(slug, page_title, raw, revision):
    lines = raw.translate(ZERO_WIDTH).splitlines()
    category = page_title
    section = "General"
    entries = []
    pages_categories = []
    current = None

    def add_entry(item):
        entries.append(item)
        if not pages_categories or pages_categories[-1] != item["category"]:
            pages_categories.append(item["category"])

    for raw_line in lines:
        line = raw_line.strip()
        if line.startswith("# "):
            category = clean(line[2:].replace("►", "")) or page_title
            section = "General"
            continue
        if line.startswith("## "):
            section = clean(line[3:].replace("▷", "")) or "General"
            continue
        if not (line.startswith("* ") or line.startswith("- ")):
            continue
        if line.startswith("***"):
            continue
        body = line[2:].strip()
        if not body or body.startswith("**Note**") or body.startswith("Note -"):
            continue
        # A catalogue item must have at least one web link.
        links = LINK_RE.findall(body)
        links = [(clean(t), u.rstrip(".,;")) for t, u in links if u.startswith("http")]
        if not links:
            continue
        bold = BOLD_LINK_RE.search(body)
        starred = bool(STAR_RE.search(body))
        primary_title, primary_url = bold.groups() if bold else links[0]
        title = clean(primary_title) or clean(links[0][0])
        if not title:
            continue
        # Everything before the first " - " is the link/alternatives block.
        # Some lines use " — " or "- " directly after the bold primary link.
        rest = ""
        desc_start = None
        for marker in (" - ", " – ", " — "):
            idx = body.find(marker)
            if idx != -1 and (desc_start is None or idx < desc_start):
                desc_start = idx
        if desc_start is not None:
            block = body[:desc_start]
            rest = clean(body[desc_start + 3:])
        else:
            # If bold primary link is followed directly by text, keep it.
            m = re.search(r"\*\*\[[^\]]+\]\([^)]+\)\*\*(.+)$", body)
            block = body[: m.start() + len(m.group(0)) - len(m.group(1))] if m else body
            rest = clean(m.group(1)) if m else ""
        # Extract alternative links and labels from the pre-description block.
        block_links = LINK_RE.findall(block)
        alternatives = []
        for label, url in block_links:
            label_c = clean(label)
            url = url.rstrip(".,;")
            if url == primary_url:
                continue
            alternatives.append({"label": label_c, "url": url})
        # Everything after the description's first supplementary link stays in
        # the description as written, so nothing important is lost.
        language = "en"
        if slug == "non-english.md":
            language = "mul"
        item = {
            "title": title[:180],
            "url": primary_url,
            "alternatives": alternatives,
            "description": rest[:700],
            "category": category,
            "section": section,
            "page": slug[:-3],
            "starred": starred,
            "language": language,
        }
        add_entry(item)
    return entries


def build(ref=None, offline_src=None):
    if offline_src:
        root = pathlib.Path(offline_src)
        meta_path = root / ".reel-fmhy-meta.json"
        meta = json.loads(meta_path.read_text()) if meta_path.exists() else {}
        revision = meta.get("revision", "local")
        raw_pages = {}
        for slug, _ in PAGES:
            p = root / slug
            if p.exists():
                raw_pages[slug] = p.read_text(encoding="utf-8", errors="replace")
        pages_meta = []
    else:
        if not ref or ref == "main":
            info = json.loads(get(f"{API}/repos/{REPO}/commits/main"))
            revision = info["sha"]
        else:
            revision = ref
        raw_pages = {}
        for slug, _ in PAGES:
            try:
                raw_pages[slug] = get(f"{RAW}/{REPO}/{revision}/docs/{slug}").decode("utf-8", "replace")
            except Exception as e:  # a missing page must not hide the rest
                print(f"skip {slug}: {e}", file=sys.stderr)
        pages_meta = []

    entries = []
    cats = {}
    for slug, title in PAGES:
        raw = raw_pages.get(slug)
        if not raw:
            continue
        items = parse_page(slug, title, raw, revision)
        entries.extend(items)
        for item in items:
            cat = cats.setdefault(item["category"], {})
            cat.setdefault(item["section"], [])
    # Build ordered nested structure using first-seen order.
    order_cat = []
    order_sec = {}
    for item in entries:
        c, s = item["category"], item["section"]
        if c not in order_cat:
            order_cat.append(c)
            order_sec[c] = []
        if s not in order_sec[c]:
            order_sec[c].append(s)
    categories = []
    for c in order_cat:
        sections = []
        for s in order_sec[c]:
            sec_items = [e for e in entries if e["category"] == c and e["section"] == s]
            for idx, e in enumerate(sec_items):
                e["index"] = len([x for x in entries if x is e]) and e.get("index")
            sections.append({"name": s, "entries": sec_items})
        categories.append({"name": c, "sections": sections})
    # Assign stable ids after ordering.
    n = 0
    for c in categories:
        for s in c["sections"]:
            for e in s["entries"]:
                e["id"] = f"fmhy-{n}"
                n += 1
    return {
        "version": 1,
        "source": f"https://github.com/{REPO}",
        "revision": revision,
        "generated_at": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "language": "en",
        "attribution": "FMHY (FreeMediaHeckYeah) catalogue, https://fmhy.net",
        "notice": "FMHY is a curated catalogue, not proof that a site is safe. Reel lists catalogue links; it does not claim that a site is playable in Reel or host any media.",
        "count": n,
        "categories": categories,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ref", default="main")
    ap.add_argument("--offline-src", help="directory of Markdown pages (tests)")
    ap.add_argument("--out", default="image/overlay/usr/share/reel/fmhy/catalogue.json")
    args = ap.parse_args()
    data = build(args.ref, args.offline_src)
    out = pathlib.Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":"))
    out.write_text(text + "\n", encoding="utf-8")
    print(f"wrote {out}: {data['count']} entries, {len(text)} bytes, revision {data['revision']}")


if __name__ == "__main__":
    main()
