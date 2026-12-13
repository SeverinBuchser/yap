# yap's marks (OSC 133) and the send key, for interactive zsh (ADR 0003).
#
# - Before each prompt: `133;D;<exit code>` when a command ran, then `133;A`.
# - When a command starts: `133;C;cmdline=<its line>`, control characters turned into spaces.
# - The send key (ESC [ 59991 ~): yap wrote a command line to $YAP_PROMPT_FILE. On an empty line
#   it runs it; while you're typing it leaves your line alone and answers `6973;typing`.
# - The Workspace's environment (ADR 0019): before each prompt, and on the reload key
#   (ESC [ 59992 u), it loads $YAP_ENV_FILE if yap wrote it since it last did, and answers
#   `6973;env;<its count>`. Nothing is typed, so nothing lands in your history.

autoload -Uz add-zsh-hook
typeset -gi _yap_ran=0 _yap_env=0

# Its own variables start with `_yap_`, so a variable the file sets can't be one of them.
_yap_load_env() {
  local _yap_file=$YAP_ENV_FILE
  [[ -n $_yap_file && -r $_yap_file ]] || return 0
  local _yap_script="$(<$_yap_file)"
  local _yap_count=${${_yap_script%%$'\n'*}#\#}
  [[ $_yap_count == <-> ]] && (( _yap_count > _yap_env )) || return 0
  eval "$_yap_script"
  _yap_env=$_yap_count
  printf '\e]6973;env;%s\a' "$_yap_count"
}
zle -N _yap_load_env

_yap_precmd() {
  local code=$?
  _yap_load_env
  (( _yap_ran )) && printf '\e]133;D;%s\a' "$code"
  _yap_ran=0
  printf '\e]133;A\a'
}

_yap_preexec() {
  _yap_ran=1
  printf '\e]133;C;cmdline=%s\a' "${1//[[:cntrl:]]/ }"
}

_yap_send() {
  local file=$YAP_PROMPT_FILE
  [[ -n $file && -r $file ]] || return 0
  local line="$(<$file)"
  command rm -f -- "$file"
  if [[ -z $BUFFER ]]; then
    BUFFER=$line
    zle accept-line
  else
    printf '\e]6973;typing\a'
  fi
}
zle -N _yap_send

# Bound at the first prompt, after your .zshrc, so a `bindkey -v` there doesn't drop it.
_yap_bind() {
  local map
  for map in emacs viins vicmd; do
    bindkey -M $map '\e[59991~' _yap_send
    bindkey -M $map '\e[59992u' _yap_load_env
  done
  add-zsh-hook -d precmd _yap_bind
}

add-zsh-hook precmd _yap_precmd
add-zsh-hook precmd _yap_bind
add-zsh-hook preexec _yap_preexec
