#!/bin/bash
# Preserve the original offline i686 download command.
exec "$(dirname -- "$0")/packages.sh" x86 "$@"
