# yap's shell integration for zsh (ADR 0003). yap points ZDOTDIR here, so zsh reads this file
# first: it gives ZDOTDIR back to you, reads your own .zshenv, and adds the integration to
# interactive shells. zsh reads your .zprofile, .zshrc and .zlogin from your ZDOTDIR after it.
if [[ -n "${YAP_ZDOTDIR+x}" ]]; then
  ZDOTDIR=$YAP_ZDOTDIR
  unset YAP_ZDOTDIR
else
  unset ZDOTDIR
fi
typeset -g _yap_here=${${(%):-%x}:A:h}
[[ -r "${ZDOTDIR:-$HOME}/.zshenv" ]] && source "${ZDOTDIR:-$HOME}/.zshenv"
[[ -o interactive ]] && source "$_yap_here/yap.zsh"
unset _yap_here
