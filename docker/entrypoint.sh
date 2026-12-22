#!/bin/sh
set -eu

# Older run_urocissa_docker.sh versions mount individual portable directories.
if [ -n "${UROCISSA_PATH:-}" ]; then
    cd "$UROCISSA_PATH/gallery-backend"
    if [ ! -e ../gallery-frontend ]; then
        ln -s /app/gallery-frontend ../gallery-frontend
    fi
fi
exec /app/gallery-backend/urocissa "$@"
