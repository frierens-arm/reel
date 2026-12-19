# Privacy

Reel works offline. The only network requests are the ones you turn on.

## With no settings

- No account, no telemetry, no analytics, no update check.
- The library scans local disks and mounted shares.
- No metadata request is made without a TMDB key.

## With a TMDB key

- A query with the title you play is sent to `api.themoviedb.org`.
- The key is stored on the stick in `reel-state/settings.json`.

## With AniList / MyAnimeList / AniSkip

- AniSkip lookups send the MyAnimeList id and episode number. The id comes from
  a public Jikan search of the local title.
- AniList search is public and needs no account.
- MyAnimeList sync uses the user name you enter; Reel does not store a password
  for it.

## With Trakt

- Watch positions are sent to `api.trakt.tv` only when you fill in a client id
  and token. Tokens are stored on the stick.

## With WebDAV / S3 sync

- `watch.json` is uploaded only to the endpoint you enter.
- WebDAV uses Basic auth over HTTPS. Use HTTPS.
- S3 uses AWS Signature V4; the secret key never leaves the device except as a
  signature.

## Extensions

The extension host receives one JSON request and no settings. A community
extension still runs on your machine and can use the network itself; only
enable an extension you trust.

## Bug reports

Reports are written locally. Nothing is uploaded. API keys, tokens, S3 secrets
and share passwords are replaced by `set (hidden)`.

## What is on the stick

`reel-state/` contains `watch.json`, `settings.json`, logs, GPU information and
reports. Anyone who has the stick can read them. It is not encrypted. Do not
put a stick with account tokens in an untrusted place.


## Browser mode and the FMHY catalogue (0.3.0)

- Firefox uses its own profile in `reel-state/browser-profile` on the stick:
  history, cookies, site sessions, passwords and downloads are controlled by
  the user in Firefox. Reel does not copy them into `settings.json`.
- uBlock Origin is the real signed extension pinned in the image. Its per-site
  overrides, custom rules and list caches stay in the Firefox profile where
  uBlock Origin supports them. Removing a temporary override restores normal
  protection.
- The FMHY catalogue is an offline snapshot from the public `fmhy/edit`
  repository. Reel stores only catalogue favourites, catalogue open history and
  custom links in `reel-state/fmhy-user.json`. It does not collect browser
  history for catalogues, does not automatically download catalogue links, and
  does not start torrents or join swarms from a listing. Opening a page is not
  a watched film.
- The FMHY catalogue runs separately from Firefox. It never receives Firefox
  passwords, site settings, cookies or blocking rules, and has no permission
  to edit blocking rules.
- `Back to Reel` uses a loopback bridge on `127.0.0.1:38123` with only
  `/return` and `/health`. It does not send data anywhere else.
- WireGuard never starts from a profile alone. The internet probe uses an
  HTTPS request to `connectivitycheck.gstatic.com/generate_204` and is shown
  separately from the tunnel interface state. An up tunnel is not proof that
  all traffic, DNS or WebRTC uses it.
- The browser is a separate process with its own profile and downloads folder.
  This is process isolation, not a claim of a hardened sandbox.
