#!/usr/bin/env bash
set -eu
exec bash "$(dirname "$0")/../api1/build.sh" windows "$@"
