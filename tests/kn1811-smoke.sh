#!/bin/sh
set -eu

work=$1
fixtures=$2
validator=$3

template="$fixtures/sing-box-template.json"
plain="$fixtures/vless-plain.txt"
base64="$fixtures/vless-base64.txt"
vps="$fixtures/vps-mock.txt"

benchmark() {
    label=$1
    shift
    busybox time -f "RSS_KIB $label %M" "$@"
}

config_path() {
    printf '%s\n' "$1" | sed -n 's/.*"config":"\([^"]*\)".*/\1/p'
}

rss_of() {
    awk -v expected="$2" '
        $1 == "Name:" { matches = ($2 == expected) }
        $1 == "VmRSS:" && matches { print $2 }
    ' "/proc/$1/status" 2>/dev/null || true
}

measure_overlap() {
    label=$1
    shift
    export KN1811_CHECKER="$validator"
    export KN1811_CHECK_PIDFILE="$work/checker-$label.pid"
    wrapper="$work/checker-$label.sh"
    cat > "$wrapper" <<'SH'
#!/bin/sh
printf '%s\n' "$$" > "$KN1811_CHECK_PIDFILE"
exec "$KN1811_CHECKER" "$@"
SH
    chmod 700 "$wrapper"

    skeen-sub update "$work/overlap-$label" "$wrapper" "$template" proxy "$@" > "$work/overlap-$label.json" &
    update_pid=$!
    peak=0
    parent_peak=0
    while kill -0 "$update_pid" 2>/dev/null; do
        parent_rss=$(rss_of "$update_pid" skeen-sub)
        if [ -n "$parent_rss" ] && [ "$parent_rss" -gt "$parent_peak" ]; then
            parent_peak=$parent_rss
        fi
        if [ -r "$KN1811_CHECK_PIDFILE" ] && read -r checker_pid < "$KN1811_CHECK_PIDFILE"; then
            checker_rss=$(rss_of "$checker_pid" sing-box)
            if [ -n "$parent_rss" ] && [ -n "$checker_rss" ]; then
                sum=$((parent_rss + checker_rss))
                if [ "$sum" -gt "$peak" ]; then
                    peak=$sum
                fi
            fi
        fi
        sleep 0.01
    done
    wait "$update_pid"
    test "$peak" -gt 0
    printf 'RSS_KIB parent_%s %s\nRSS_KIB overlap_%s %s\n' "$label" "$parent_peak" "$label" "$peak"
}

awk 'BEGIN {
    for (i = 1; i < 1024; i++)
        printf "hysteria2://mock-password@server-%d.example.invalid:443?sni=mock.example.invalid#Mock\n", i
}' > "$work/stress.txt"

for repetition in 1 2 3; do
    candidate="$work/generated-$repetition.json"
    benchmark generate_4 skeen-sub generate "$template" proxy "$candidate" \
        mock-a "$plain" mock-b "$base64" vps "$vps"
    benchmark generate_1024 skeen-sub generate "$template" proxy "$work/stress-$repetition.json" \
        mock-a "$plain" stress "$work/stress.txt"
    benchmark check_4 "$validator" check -c "$candidate"
    state="$work/state-$repetition"
    first=$(benchmark update_4 skeen-sub update "$state" "$validator" "$template" proxy \
        mock-a "$plain" mock-b "$base64" vps "$vps")
    first_config=$(config_path "$first")
    test -f "$state/$first_config"

    next=$(benchmark update_1024 skeen-sub update "$state" "$validator" "$template" proxy \
        mock-a "$plain" stress "$work/stress.txt")
    next_config=$(config_path "$next")
    test "$next_config" != "$first_config"
    test -f "$state/$next_config"

    restored=$(skeen-sub rollback "$state" "$validator")
    test "$(config_path "$restored")" = "$first_config"
    "$validator" check -c "$state/$first_config"

    if [ "$#" -eq 5 ]; then
        url_file=$4
        ca_file=$5
        remote_state="$work/https-$repetition"
        remote=$(benchmark https_update_2 skeen-sub update "$remote_state" "$validator" "$template" proxy \
            mock-a "$plain" --https mock-b "$url_file" --ca-file "$ca_file")
        remote_config=$(config_path "$remote")
        test -f "$remote_state/$remote_config"

        umask 077
        printf '%s\n' 'https://127.0.0.1:1/unreachable' > "$work/unreachable-$repetition.url"
        stale=$(skeen-sub update "$remote_state" "$validator" "$template" proxy \
            mock-a "$plain" --https mock-b "$work/unreachable-$repetition.url" --ca-file "$ca_file")
        test "$(config_path "$stale")" = "$remote_config"
        printf '%s\n' "$stale" | grep -q '"status":"stale"'
    fi
done

measure_overlap 4 mock-a "$plain" mock-b "$base64" vps "$vps"
measure_overlap 1024 mock-a "$plain" stress "$work/stress.txt"

echo KN1811_SMOKE_PASS
