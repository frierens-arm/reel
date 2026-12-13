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
