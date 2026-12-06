# yap's shell integration for fish (ADR 0003). yap adds its folder to XDG_DATA_DIRS, so fish reads
# this from vendor_conf.d; it gives XDG_DATA_DIRS back to you, then adds the marks (OSC 133) and the
# send key to interactive shells.

if set -q YAP_XDG_DATA_DIRS
    if test -n "$YAP_XDG_DATA_DIRS"
        set -gx XDG_DATA_DIRS $YAP_XDG_DATA_DIRS
    else
        set -e XDG_DATA_DIRS
    end
    set -e YAP_XDG_DATA_DIRS
end

if status is-interactive
    function __yap_prompt --on-event fish_prompt
        printf '\e]133;A\a'
    end

    function __yap_preexec --on-event fish_preexec
        printf '\e]133;C;cmdline=%s\a' (string replace -ra '[[:cntrl:]]' ' ' -- "$argv")
    end

    function __yap_postexec --on-event fish_postexec
        printf '\e]133;D;%s\a' $status
    end

    function __yap_send
        set -l file $YAP_PROMPT_FILE
        test -n "$file" -a -r "$file"; or return 0
        set -l line (string collect < $file)
        command rm -f -- $file
        if test -z (commandline | string collect)
            commandline -- $line
            commandline -f execute
        else
            printf '\e]6973;typing\a'
        end
    end

    # Bound at the first prompt, after your config.fish chose its key bindings.
    function __yap_bind --on-event fish_prompt
        bind \e\[59991~ __yap_send
        bind -M insert \e\[59991~ __yap_send
        functions -e __yap_bind
    end
end
