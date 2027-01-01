#!/bin/sh
# The Backend of the relay Plugin, for the tests. It writes its pid to `pid` and every line it reads
# to `received` in its folder, says each line back to its Card, and acts on a few messages:
# "say" sends the command a message, "answer" responds, "exit" exits with 0, "fail" fails,
# "stubborn" makes it ignore SIGTERM once its stdin ends, "path" tells its Card its `PATH`,
# "terminal" asks for a Terminal running `echo from relay`, and "blank terminal" asks for one with
# a blank command line. "heard terminal" (running `echo from relay`) and "long terminal" (running
# `cat`, which waits for input) ask for one with the id `login`, to hear when its command ends.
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
    *'"message":"terminal"'*) say terminal '"echo from relay"' ;;
    *'"message":"blank terminal"'*) say terminal '"  "' ;;
    *'"message":"heard terminal"'*) say terminal '{"run":"echo from relay","id":"login"}' ;;
    *'"message":"long terminal"'*) say terminal '{"run":"cat","id":"login"}' ;;
  esac
done
if [ -n "$stubborn" ]; then
  trap '' TERM
  while :; do sleep 1; done
fi
