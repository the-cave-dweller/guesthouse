#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# The viewer patch and Rust helper sources use this precise version of the
# build dependencies. It is an ancestor of the catalog, never a runtime.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
rev=$(cat "$here/sdk-revision")
if ! git -C "$here" cat-file -e "$rev^{commit}" 2>/dev/null; then
    echo 'Building native helpers needs the full Git history. Use git fetch --unshallow on shallow clones.' >&2
    exit 1
fi
git -C "$here/../.." archive "$rev" | tar -xf - -C "${1:?Specify an empty source directory}"
