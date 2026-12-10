# Return 1 only when this slot is missing or mismatched. Other failures, including
# an unavailable checksum tool, must not be interpreted as a request to reinstall.
helper_matches() {
    local binary="$1" marker="$2" expected="$3" mode="$4" recorded actual
    [ -f "$binary" ] && [ ! -L "$binary" ] && [ -x "$binary" ] || return 1
    [ -f "$marker" ] && [ ! -L "$marker" ] || return 1
    recorded=$(cat "$marker") || return 2
    [ "$recorded" = "$expected" ] || return 1
    [ "$mode" = full ] || return 0
    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum < "$binary") || return 2
    elif command -v shasum >/dev/null 2>&1; then
        actual=$(shasum -a 256 < "$binary") || return 2
    else
        echo "Wormhole needs sha256sum or shasum on this host to verify its helper" >&2
        return 2
    fi
    [ "${actual%% *}" = "$expected" ]
}

# Older helpers read skills from a shared path. The new helper reads its own
# resources beside the executable, so a stale legacy link cannot block it.
ensure_legacy_resources() {
    local resources="$1" legacy_root="$2" legacy="$2/bundled_resources"
    [ -e "$legacy" ] || [ -L "$legacy" ] || (
        umask 077
        mkdir -p "$legacy_root" && ln -sT "$resources" "$legacy"
    ) || :
}

# These two shipped helpers predate background jobs. Retire only verified,
# idle copies, including the original flat install. Keep shared resources,
# daemon data, manual installs and versions used by other Galaxy clients.
retire_obsolete_helper() {
    local dir="$1" binary="$1/$2" obsolete="$3" process
    [ ! -L "$dir" ] && [ -d /proc/self ] || return 0
    helper_matches "$binary" "$binary.wormhole-version" "$obsolete" marker || return 0
    for process in /proc/[0-9]*/exe; do
        [ "$process" -ef "$binary" ] && return 0
    done
    helper_matches "$binary" "$binary.wormhole-version" "$obsolete" full || return 0
    rm -f "$binary" "$binary.wormhole-version"
}
retire_obsolete_helpers() {
    local root="$1" name="$2" version="$3" obsolete
    [ ! -L "$root" ] && [ ! -L "$root/versions" ] || return 0
    for obsolete in \
        1cae6bc96e9b8f3274740cc3e46987e504cf3d3b47caec9fb640affb7f4f026b \
        9d0e0d89eccc6a742e0973bebedede45247b790dc0480976cdc3ab4d285ae4ed
    do
        [ "$obsolete" != "$version" ] || continue
        retire_obsolete_helper "$root/versions/$obsolete" "$name" "$obsolete" || :
        retire_obsolete_helper "$root" "$name" "$obsolete" || :
    done
}
