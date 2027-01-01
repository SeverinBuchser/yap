# yap's shell integration for fish (ADR 0003). yap adds its folder to XDG_DATA_DIRS, so fish reads
# this from vendor_conf.d; it gives XDG_DATA_DIRS back to you, then adds the marks (OSC 133), the
# send key, and the Workspace's environment to interactive shells.

if set -q YAP_XDG_DATA_DIRS
    if test -n "$YAP_XDG_DATA_DIRS"
        set -gx XDG_DATA_DIRS $YAP_XDG_DATA_DIRS
    else
        set -e XDG_DATA_DIRS
    end
    set -e YAP_XDG_DATA_DIRS
end

if status is-interactive
    # The Workspace's environment (ADR 0019): before each prompt, and on the reload key
    # (ESC [ 59992 u), it loads $YAP_ENV_FILE if yap wrote it since it last did, and answers
    # `6973;env;<its count>`. Nothing is typed, so nothing lands in your history.
    set -g __yap_env 0
    function __yap_load_env
        set -l file $YAP_ENV_FILE
        test -n "$file" -a -r "$file"; or return 0
        set -l script (string collect < $file)
        set -l count (string split -m1 \n -- $script)[1]
        set count (string replace -r '^#' '' -- $count)
        string match -qr '^[0-9]+$' -- $count; or return 0
        test $count -gt $__yap_env; or return 0
        printf '%s\n' $script | source
        set -g __yap_env $count
        printf '\e]6973;env;%s\a' $count
    end

    function __yap_prompt --on-event fish_prompt
        __yap_load_env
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
        # fish 3 binds these keys as they're sent, fish 4 as the keys it reads them as.
        for key in \e\[59991u \uEA57
            bind $key __yap_send
            bind -M insert $key __yap_send
        end
        for key in \e\[59992u \uEA58
            bind $key __yap_load_env
            bind -M insert $key __yap_load_env
        end
        functions -e __yap_bind
    end
end
