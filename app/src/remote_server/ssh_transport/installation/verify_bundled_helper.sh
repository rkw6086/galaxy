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

# Shipped helpers read skills from a shared path. Create the link only after
# the target slot exists, including when a previous install stopped between
# publishing the slot and linking its resources.
ensure_legacy_resources() {
    local resources="$1" legacy_root="$2" legacy="$2/bundled_resources" attempt
    [ -d "$legacy" ] && return 0
    if [ ! -e "$legacy" ] && [ ! -L "$legacy" ]; then
        (umask 077; mkdir -p "$legacy_root") || return 2
        ln -sT "$resources" "$legacy" || [ -d "$legacy" ] || [ -L "$legacy" ] || return 2
    fi
    if [ -L "$legacy" ] && [ ! -d "$legacy" ]; then
        # Allow a concurrently created link's target to appear. Never replace
        # the link: an existing helper may be using that location.
        for attempt in 1 2 3; do
            sleep 1
            [ -d "$legacy" ] && return 0
        done
    fi
    [ -d "$legacy" ] && return 0
    echo "Wormhole cannot access its bundled resources directory at $legacy" >&2
    return 2
}
