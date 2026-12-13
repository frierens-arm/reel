#!/bin/sh
# Fetch a small Zig and make a C compiler wrapper for the aarch64 cross build.
# Zig carries its own libc and linker, so the build host needs no cross
# toolchain. (Zig is only used to link; no Zig code is in Reel.)
set -eu
BUILD=${1:?build dir}
TOOLS=$BUILD/tools
ZIG=$TOOLS/zig/zig
if [ ! -x "$ZIG" ]; then
    mkdir -p "$TOOLS/zig"
    arch=$(uname -m)
    case "$arch" in
        x86_64) zarch=x86_64 ;;
        aarch64|arm64) zarch=aarch64 ;;
        *) echo "unsupported host arch for zig: $arch" >&2; exit 1 ;;
    esac
    url="https://ziglang.org/download/0.14.1/zig-$zarch-linux-0.14.1.tar.xz"
    tmp=$TOOLS/zig.tar.xz
    curl -fsSL -o "$tmp" "$url"
    tar -xf "$tmp" -C "$TOOLS/zig" --strip-components=1
    rm -f "$tmp"
fi
cat > "$TOOLS/bin/aarch64-linux-gnu-cc" <<EOF
#!/bin/sh
# rustc passes this GNU ld option for aarch64. Zig's lld rejects it and the
# erratum workaround is not needed for a general-purpose image, so drop it.
n=\$#
i=0
while [ \$i -lt \$n ]; do
    a=\$1
    shift
    case "\$a" in
        -Wl,--fix-cortex-a53-843419|--fix-cortex-a53-843419) ;;
        *) set -- "\$@" "\$a" ;;
    esac
    i=\$((i + 1))
done
exec "$ZIG" cc -target aarch64-linux-gnu "\$@"
EOF
cat > "$TOOLS/bin/zig-ar" <<EOF
#!/bin/sh
exec "$ZIG" ar "\$@"
EOF
chmod +x "$TOOLS/bin/aarch64-linux-gnu-cc" "$TOOLS/bin/zig-ar"
