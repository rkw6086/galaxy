# The caller supplies the install roots, upload, validated SHA-256, and executable name.
set -eu
umask 077
slot="$root/versions/$version"
work=
cleanup() {
    [ -z "$work" ] || rm -rf "$work"
    rm -f "$upload"
}
trap cleanup EXIT
mkdir -p "$root/versions"
work=$(mktemp -d "$root/versions/.install.XXXXXXXX")
tar -xzf "$upload" -C "$work"

# Both Galaxy channels ship the standalone OSS executable in this archive.
payload="$work/galaxy-ai-oss"
chmod +x "$payload"
if ! helper_matches "$payload" "$work/wormhole-version" "$version" full; then
    echo "The bundled Wormhole helper does not match the expected SHA-256 ($version)" >&2
    exit 1
fi
"$payload" --version >/dev/null
[ -d "$work/resources" ]
if [ "$payload" != "$work/$name" ]; then mv "$payload" "$work/$name"; fi
mv "$work/wormhole-version" "$work/$name.wormhole-version"

# Publish only after the replacement has passed verification. A racing normal
# install must keep the winner's inode so both sessions reach the same daemon.
if mv -T "$work" "$slot" 2>/dev/null; then
    work=
else
    [ -d "$slot" ] && [ ! -L "$slot" ] || { echo "Invalid Wormhole install directory: $slot" >&2; exit 1; }
    if [ ! -d "$slot/resources" ]; then
        mv -T "$work/resources" "$slot/resources" || [ -d "$slot/resources" ]
    fi
    if [ "${replace:-false}" = true ] || ! helper_matches "$slot/$name" "$slot/$name.wormhole-version" "$version" full; then
        mv -fT "$work/$name" "$slot/$name"
        mv -fT "$work/$name.wormhole-version" "$slot/$name.wormhole-version"
    fi
fi

ensure_legacy_resources "$slot/resources" "$legacy_root"
