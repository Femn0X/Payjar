#!/bin/bash
# Host regression tests. The interpreter gets a clean environment and no tools.
set -euo pipefail
cd "$(dirname "$0")/.."
core=$PWD/system/fnd
sandbox=$(mktemp -d)
trap 'rm -rf -- "$sandbox"' EXIT
cd "$sandbox"
mkdir 'test dir'
ln -s original link
umask 022

fnd() { env -i HOME="$sandbox" PATH='' LC_ALL=C /bin/bash "$core" "$@"; }
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }
reject() {
    local rc=0
    fnd -c "$1" >out 2>err || rc=$?
    [[ $rc == "$2" && -s err ]] || fail "expected status $2 for $1, got $rc"
}

fnd <<'COMMANDS' >result
cd "test dir"
write "a b" 'first  line'
append a\ b "second \"line\""
cat "a b"
write .hidden ""
ls
cd
config prompt lab-1
config color on
config umask 077
config
exit
write should-not-exist bad
COMMANDS
[[ $(<result) == 'first  line
second "line"
.hidden
a\ b
prompt lab-1
color on
umask 0077' ]] || fail 'quoting, listing or configuration'
[[ ! -e should-not-exist && -f 'test dir/.hidden' ]] || fail 'exit or empty argument'

fnd -c 'write original safe'
reject 'write original again' 1
reject 'append link changed' 1
reject 'write /dev/null test' 1
reject 'cat missing' 1
reject 'cd missing' 1
reject 'ls original' 1
reject 'cat' 2
reject "write bad 'unclosed" 2
reject "write bad trailing\\" 2
reject "config prompt \$HOME" 2
reject 'config umask 999' 2
reject 'config color maybe' 2
reject 'mount /dev/vda ext4 rw' 127
reject 'echo unexpected' 127
reject 'exit now' 2
printf -v too_long '%4097s' ''
reject "$too_long" 2
[[ $(<original) == safe && ! -e bad ]] || fail 'invalid input changed files'

# Shell metacharacters must survive as data.
# shellcheck disable=SC2016
literal='$(>injected) ; >victim | & $HOME * ${@} %s'
fnd -c "write literal $literal"
[[ $(<literal) == "$literal" && ! -e injected && ! -e victim ]] || fail 'shell evaluation'
printf 'no final newline' >raw
fnd -c 'cat raw' >copy
cmp raw copy
[[ $(printf 'pwd' | fnd) == "$PWD" ]] || fail 'unterminated final command'
[[ $(fnd -c 'info') == *'Kernel     Linux'* ]] || fail 'system info'
printf 'PASS Bash-only commands, quoting, literal input, errors and file safety\n'
