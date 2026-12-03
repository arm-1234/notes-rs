#!/usr/bin/env bash
set -euo pipefail

usage() {
    echo "usage: scripts/new-project.sh <name> [destination]" >&2
    echo "  name         lowercase letters and digits, starting with a letter (e.g. orders)" >&2
    echo "  destination  defaults to ../<name>-rs" >&2
    exit 1
}

[[ $# -ge 1 && $# -le 2 ]] || usage
name="$1"
[[ "$name" =~ ^[a-z][a-z0-9]*$ ]] || usage

template_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dest="${2:-$template_dir/../$name-rs}"

if [[ -e "$dest" ]]; then
    echo "error: $dest already exists" >&2
    exit 1
fi

rsync -a \
    --exclude target \
    --exclude .git \
    --exclude '*.db' --exclude '*.db-shm' --exclude '*.db-wal' \
    --exclude .env \
    --exclude scripts/new-project.sh \
    "$template_dir/" "$dest/"
rmdir "$dest/scripts" 2>/dev/null || true

cd "$dest"

grep -rIl --exclude=Cargo.lock -E 'notes[-_](api|biz|data|service|server|rs)|notes\.db' . \
    | xargs perl -pi -e "
        s/\bnotes-(api|biz|data|service|server|rs)\b/${name}-\$1/g;
        s/\bnotes_(api|biz|data|service|server)\b/${name}_\$1/g;
        s/\bnotes\.db\b/${name}.db/g;
    "
rm -f Cargo.lock

echo "created $(cd "$dest" && pwd)"
echo "next: cd $dest && git init && make check"
