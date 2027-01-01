# yap's shell integration for bash (ADR 0003). yap starts bash as `bash --rcfile <this> -i`, so it
# reads this instead of your .bashrc. It reads your startup files as a login shell would, then adds
# yap's marks and the send key. bash older than 4 (macOS's /bin/bash) can't read or set its own
# line from a key, so it gets only your files, and the Workspace's environment at each prompt.

if [[ -n $YAP_BASH_LOGIN ]]; then
  unset YAP_BASH_LOGIN
  [[ -r /etc/profile ]] && . /etc/profile
  if [[ -r ~/.bash_profile ]]; then . ~/.bash_profile
  elif [[ -r ~/.bash_login ]]; then . ~/.bash_login
  elif [[ -r ~/.profile ]]; then . ~/.profile
  fi
else
  [[ -r ~/.bashrc ]] && . ~/.bashrc
fi

# The Workspace's environment (ADR 0019): before each prompt, and on the reload key
# (ESC [ 59992 u), it loads $YAP_ENV_FILE if yap wrote it since it last did, and answers
# `6973;env;<its count>`. Nothing is typed, so nothing lands in your history. Its own variables
# start with `_yap_`, so a variable the file sets can't be one of them.
_yap_env=0
_yap_load_env() {
  local _yap_file=$YAP_ENV_FILE _yap_script _yap_count
  [[ -n $_yap_file && -r $_yap_file ]] || return 0
  IFS= read -r -d '' _yap_script < "$_yap_file"
  _yap_count=${_yap_script%%$'\n'*}
  _yap_count=${_yap_count#\#}
  [[ $_yap_count =~ ^[0-9]+$ ]] && (( _yap_count > _yap_env )) || return 0
  eval "$_yap_script"
  _yap_env=$_yap_count
  printf '\e]6973;env;%s\a' "$_yap_count"
}

if (( BASH_VERSINFO[0] < 4 )); then
  PROMPT_COMMAND="_yap_load_env${PROMPT_COMMAND:+;$PROMPT_COMMAND}"
else
  _yap_ran=0
  _yap_ready=0

  # First in PROMPT_COMMAND, to read the command's exit code before anything else changes it.
  _yap_status() {
    _yap_code=$?
    _yap_ready=0
  }

  # Last in PROMPT_COMMAND, so the DEBUG trap ignores what runs before it.
  _yap_prompt() {
    _yap_load_env
    (( _yap_ran )) && printf '\e]133;D;%s\a' "$_yap_code"
    _yap_ran=0
    printf '\e]133;A\a'
    _yap_ready=1
  }

  _yap_preexec() {
    (( _yap_ready )) || return 0
    # A key's command (`bind -x`) isn't one you ran.
    [[ -n ${READLINE_POINT+x} ]] && return 0
    _yap_ready=0
    _yap_ran=1
    printf '\e]133;C;cmdline=%s\a' "${BASH_COMMAND//[[:cntrl:]]/ }"
  }

  # bash can't run a line from a key: it fills the line and answers `6973;ready`, and yap presses
  # Enter.
  _yap_send() {
    local file=$YAP_PROMPT_FILE
    [[ -n $file && -r $file ]] || return 0
    # Not `$(<"$file")`: in bash 5.2, a command substitution in a key's command makes the line it
    # fills lose every word but the first, and so the Prompt.
    local line
    IFS= read -r -d '' line < "$file"
    command rm -f -- "$file"
    if [[ -z $READLINE_LINE ]]; then
      READLINE_LINE=$line
      READLINE_POINT=${#line}
      printf '\e]6973;ready\a'
    else
      printf '\e]6973;typing\a'
    fi
  }

  PROMPT_COMMAND="_yap_status${PROMPT_COMMAND:+;$PROMPT_COMMAND};_yap_prompt"
  trap '_yap_preexec' DEBUG
  bind -m emacs -x '"\e[59991u": _yap_send'
  bind -m vi-insert -x '"\e[59991u": _yap_send'
  bind -m emacs -x '"\e[59992u": _yap_load_env'
  bind -m vi-insert -x '"\e[59992u": _yap_load_env'
fi
