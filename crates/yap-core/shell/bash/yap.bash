# yap's shell integration for bash (ADR 0003). yap starts bash as `bash --rcfile <this> -i`, so it
# reads this instead of your .bashrc. It reads your startup files as a login shell would, then adds
# yap's marks and the send key. bash older than 4 (macOS's /bin/bash) can't read or set its own
# line from a key, so it only gets your files.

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

if (( BASH_VERSINFO[0] >= 4 )); then
  _yap_ran=0
  _yap_ready=0

  # First in PROMPT_COMMAND, to read the command's exit code before anything else changes it.
  _yap_status() {
    _yap_code=$?
    _yap_ready=0
  }

  # Last in PROMPT_COMMAND, so the DEBUG trap ignores what runs before it.
  _yap_prompt() {
    (( _yap_ran )) && printf '\e]133;D;%s\a' "$_yap_code"
    _yap_ran=0
    printf '\e]133;A\a'
    _yap_ready=1
  }

  _yap_preexec() {
    (( _yap_ready )) || return 0
    _yap_ready=0
    _yap_ran=1
    printf '\e]133;C;cmdline=%s\a' "${BASH_COMMAND//[[:cntrl:]]/ }"
  }

  # bash can't run a line from a key: it fills the line and answers `6973;ready`, and yap presses
  # Enter.
  _yap_send() {
    local file=$YAP_PROMPT_FILE
    [[ -n $file && -r $file ]] || return 0
    local line
    line=$(<"$file")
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
  bind -m emacs -x '"\e[59991~": _yap_send'
  bind -m vi-insert -x '"\e[59991~": _yap_send'
fi
