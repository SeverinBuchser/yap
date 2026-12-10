#!/bin/sh
# The Backend of the relay Plugin, for the tests. It writes its pid to `pid` and every line it reads
# to `received` in its folder, says each line back to its Card, and acts on a few messages:
# "say" sends the command a message, "answer" responds, "exit" exits with 0, "fail" fails, and
# "stubborn" makes it ignore SIGTERM once its stdin ends, and "path" tells its Card its `PATH`.
. ./lib/say.sh
echo $$ > pid
stubborn=
while IFS= read -r line; do
  echo "$line" >> received
  say card "$line"
  case "$line" in
    *'"message":"say"'*) say command '"said"' ;;
    *'"message":"answer"'*) say respond '"answered"' ;;
    *'"message":"exit"'*) exit 0 ;;
    *'"message":"fail"'*) echo "first line" >&2; echo "it broke" >&2; exit 3 ;;
    *'"message":"stubborn"'*) stubborn=1 ;;
    *'"message":"path"'*) say card "\"$PATH\"" ;;
  esac
done
if [ -n "$stubborn" ]; then
  trap '' TERM
  while :; do sleep 1; done
fi
