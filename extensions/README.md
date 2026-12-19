# Reel extensions

Reel ships **no content sources**. This folder holds two small, harmless
curated extensions so the store has something to show:

| Id | What it does | Network |
| --- | --- | --- |
| `intro-db` | Asks the public AniSkip API for opening and ending timings. | `api.aniskip.com` only |
| `next-up` | Picks the next episode from files the user already has. | none |

Nothing here streams, links to or downloads films, TV shows or anime. The
extensions folder is a demonstration of the extension API, not a source list.

## Manifest

```json
{
  "id": "intro-db",
  "name": "Intro database",
  "description": "One line for the store card.",
  "category": "playback",
  "version": "1.0.0",
  "entry": "./provider",
  "permissions": ["network:aniskip.com"]
}
```

* `id`: `[a-z0-9-]{1,40}`. It becomes a folder name, so anything else is
  rejected.
* `entry`: a file inside the extension folder. Absolute paths and `..` are
  rejected.
* `permissions`: a short, human-readable list. Reel shows it; it does not
  grant operating-system permissions.

## Protocol

Reel starts `reel-ext-host --dir <folder>`, writes one JSON value on stdin
and reads one JSON value from stdout:

```json
{"action":"skip-times","payload":{"mal_id":52991,"episode":1,"duration":1440}}
```

```json
{"intervals":[{"start":3.5,"end":93.5}]}
```

An error is `{"error":"short reason"}`. The extension never gets settings,
API keys, watch state or a terminal.

## Isolation

* Separate process. No extension code runs inside the player.
* Empty environment. Only `PATH`, `HOME`, `REEL_EXT_DIR`, `TMPDIR`, `LANG`
  and `LC_ALL` are set by the host.
* One request, one reply. The host is stopped after 10 seconds.
* Community archives must be `.tar.gz`, carry a SHA-256 in the index, and
  may contain only regular files and folders. Absolute paths, `..`, links
  and device files are rejected before extraction.
* Installed extensions live in `reel-state/extensions/<id>` and can be
  turned off in the store at any time.

## Community index

A community index is JSON, served over HTTPS (plain HTTP only for
`127.0.0.1` and `localhost` in development):

```json
{
  "version": 1,
  "extensions": [
    {
      "id": "example",
      "name": "Example",
      "description": "What it does.",
      "category": "library",
      "version": "1.0.0",
      "permissions": [],
      "url": "https://example.org/example.tar.gz",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
    }
  ]
}
```

Reel validates every entry, skips invalid ones, and stores only the
normalized list. Bad ids, non-HTTPS URLs, missing checksums and archives
with unsafe paths are refused.

## Adding a board or an extension

This folder is copied to `/usr/share/reel/extensions` in the image. Add a
folder with `extension.json` and a provider, make the provider executable,
and it appears in the store. Keep it small and keep the protocol above.


## Bundled catalogue extension

`fmhy-catalogue` is a metadata-only store entry for the FMHY catalogue. It has
no provider process and no permissions; the search and refresh code is part of
Reel so it works offline and never receives browser data, passwords, site
settings or blocking rules. See `app/reel/src/fmhy.rs` and
`image/overlay/usr/share/reel/fmhy/catalogue.json`.
