# Security

## Reporting

Open a private security advisory on GitHub, or mail the maintainer listed in
the repository profile. Do not open a public issue for a vulnerability.

Please include the Reel version (`reel --version`), the architecture, the GPU
log from `reel-state/logs/gpu.log` and the shortest steps to reproduce.

## Model

Reel is a single-user kiosk that boots from a stick and runs as root. That is a
deliberate trade-off for a live system that must mount disks, start a display
server and reach the network without a login. It is not a hardened multi-user
system. Do not use it on a machine you do not control.

- All media disks are mounted **read-only**.
- The squashfs root is read-only with a RAM overlay. The stick is writable at
  `/reel` for state, logs and user settings only.
- The extension host runs in a separate process with a cleared environment, a
  working directory inside the extension, one JSON request/response and a 10 s
  timeout. It gets no API keys. It is not a security sandbox against a
  malicious extension: only install extensions you trust.
- API keys and sync credentials are stored in `reel-state/settings.json` on the
  stick, not in this repository. Bug reports redact them.
- Secure Boot is not supported by the shipped unsigned boot loader. If you
  enable it, sign the image yourself with your own key.

## Supported versions

Only the latest release is supported. Reel is pre-1.0; fixes land on `main`.
