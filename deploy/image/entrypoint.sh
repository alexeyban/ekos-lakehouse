#!/bin/sh
# Secrets that a platform mounts as files become environment variables (EKOS RFC 0232): with
# EKOS_SECRETS_DIR set, each file there whose name may be a variable's, unless the environment sets it
# already. Then the command runs. No value is printed.
set -eu
if [ -n "${EKOS_SECRETS_DIR:-}" ] && [ -d "$EKOS_SECRETS_DIR" ]; then
    for file in "$EKOS_SECRETS_DIR"/*; do
        [ -f "$file" ] || continue
        name=$(basename "$file")
        case "$name" in
            '' | [0-9]* | *[!A-Za-z0-9_]*) continue ;;
            *) ;;
        esac
        if eval "[ -n \"\${$name+x}\" ]"; then
            continue
        fi
        value=$(cat "$file")
        export "$name=$value"
    done
fi
# Dagster refuses a home that is not there.
[ -z "${DAGSTER_HOME:-}" ] || mkdir -p "$DAGSTER_HOME"
exec "$@"
