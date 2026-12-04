#!/system/bin/sh

DATA=/data/adb/secreto_space
SNAP=$DATA/stock_snapshot.json

# Tell the watchdog to stop before it can restart the daemon. service.sh also
# exits on its own once the module directory is gone; this marker closes the
# window where the directory still exists but the daemon must not come back.
mkdir -p "$DATA" 2>/dev/null
touch "$DATA/.uninstalling" 2>/dev/null

# 1. Ask the daemon to shut down cleanly. restore_all() writes a dozen knobs,
#    so give it up to 10 s instead of the old fixed 1 s before using -9.
if [ -S /data/local/tmp/secreto.sock ]; then
    printf "stop\n" | nc -U /data/local/tmp/secreto.sock 2>/dev/null || true
    i=0
    while [ $i -lt 20 ] && pidof secretod >/dev/null 2>&1; do
        sleep 0.5
        i=$((i + 1))
    done
fi

# 2. Stop the watchdog, then any daemon that survived the graceful stop.
for p in $(ps -A -o PID,ARGS 2>/dev/null | grep "secreto_space/service.sh" | grep -v grep | awk '{print $1}'); do
    kill -9 "$p" 2>/dev/null || true
done
for p in $(pidof secretod 2>/dev/null); do
    kill -9 "$p" 2>/dev/null || true
done

# 3. Wake every app the session engine slept, before the journal is removed.
if [ -f "$DATA/sleeping.list" ]; then
    while read -r pkg mode; do
        if [ -n "$pkg" ]; then
            cmd appops set "$pkg" RUN_IN_BACKGROUND "${mode:-default}" 2>/dev/null || true
        fi
    done < "$DATA/sleeping.list"
fi

# 4. Restore stock knobs. The daemon normally does this on `stop`; this is the
#    fallback for a dead socket, a killed daemon, or an interrupted session.
#    Values come from the persistent stock snapshot when it exists, then from
#    the A50 defaults in rollback.rs (restore_hardcoded_stock).
json_str() {
    [ -f "$SNAP" ] || return 0
    sed -n "s/^[[:space:]]*\"$1\":[[:space:]]*\"\([^\"]*\)\".*/\1/p" "$SNAP" | head -n 1
}
json_num() {
    [ -f "$SNAP" ] || return 0
    sed -n "s/^[[:space:]]*\"$1\":[[:space:]]*\([0-9][0-9]*\).*/\1/p" "$SNAP" | head -n 1
}
w() {
    if [ -n "$2" ] && [ -e "$1" ]; then
        printf '%s\n' "$2" > "$1" 2>/dev/null || true
    fi
}

GPU_GOV=$(json_str gpu_governor);   [ -n "$GPU_GOV" ] || GPU_GOV=Interactive
GPU_MIN=$(json_num gpu_min_clock);  [ -n "$GPU_MIN" ] || GPU_MIN=260000
C0_GOV=$(json_str cpu0_gov);        [ -n "$C0_GOV" ]  || C0_GOV=energy_adaptive
C0_MIN=$(json_num cpu0_min);        [ -n "$C0_MIN" ]  || C0_MIN=702000
C0_MAX=$(json_num cpu0_max);        [ -n "$C0_MAX" ]  || C0_MAX=1742000
C4_GOV=$(json_str cpu4_gov);        [ -n "$C4_GOV" ]  || C4_GOV=energy_adaptive
C4_MIN=$(json_num cpu4_min);        [ -n "$C4_MIN" ]  || C4_MIN=1040000
C4_MAX=$(json_num cpu4_max);        [ -n "$C4_MAX" ]  || C4_MAX=2314000
NET_CC=$(json_str net_cc);          [ -n "$NET_CC" ]  || NET_CC=westwood
SWP=$(json_str vm_swappiness)
VFS=$(json_str vm_vfs_cache_pressure)
HEADS=$(json_str heads_up_enabled); [ -n "$HEADS" ]   || HEADS=1
BRIGHT=$(json_str screen_brightness_mode); [ -n "$BRIGHT" ] || BRIGHT=0

# Undo an experimental render scale and its journal.
wm size reset 2>/dev/null || true
rm -f "$DATA/wm_size.journal"

w /sys/kernel/gpu/gpu_governor "$GPU_GOV"
w /sys/kernel/gpu/gpu_min_clock "$GPU_MIN"
w /sys/devices/system/cpu/cpu0/cpufreq/scaling_min_freq "$C0_MIN"
w /sys/devices/system/cpu/cpu4/cpufreq/scaling_min_freq "$C4_MIN"
# Raise the ceilings after lowering the floors so min never exceeds max.
w /sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq "$C0_MAX"
w /sys/devices/system/cpu/cpu4/cpufreq/scaling_max_freq "$C4_MAX"
w /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor "$C0_GOV"
w /sys/devices/system/cpu/cpu4/cpufreq/scaling_governor "$C4_GOV"
w /proc/sys/net/ipv4/tcp_congestion_control "$NET_CC"
w /proc/sys/vm/swappiness "$SWP"
w /proc/sys/vm/vfs_cache_pressure "$VFS"
settings put global heads_up_notifications_enabled "$HEADS" 2>/dev/null || true
settings put system screen_brightness_mode "$BRIGHT" 2>/dev/null || true
printf '1\n' > /sys/class/power_supply/battery/charging_enabled 2>/dev/null || true

# 5. Remove the files the daemon created outside its own data directory.
rm -f /data/powercfg.sh
rm -f "$DATA/cur_powermode.txt"
rm -f /data/local/tmp/secreto.sock
rm -f /data/local/tmp/secreto-snapshot.json
rm -f /data/local/tmp/secretod.log
rm -f /data/local/tmp/secretod.log.1

# 6. The module installed the app; remove it again so no orphan stays behind.
pm uninstall com.secreto.space >/dev/null 2>&1 || true

# 7. Keep the user's exports and session history: back them up, then delete the
#    data directory only if the backup actually succeeded.
REMOVE_DATA=1
BACKUP=""
if [ -d "$DATA" ]; then
    if [ -s "$DATA/session_history.json" ] || [ -f "$DATA/game_profiles.json" ] \
        || [ -n "$(ls -A "$DATA/exports" 2>/dev/null)" ]; then
        BACKUP="/data/adb/secreto_space-backup-$(date +%Y%m%d-%H%M%S).tar.gz"
        if tar -czf "$BACKUP" -C /data/adb secreto_space 2>/dev/null; then
            log -t SecretoSpace "user data saved to $BACKUP"
        else
            REMOVE_DATA=0
            log -t SecretoSpace "backup failed, keeping $DATA"
        fi
    fi
fi

if [ "$REMOVE_DATA" = "1" ]; then
    rm -rf "$DATA"
else
    rm -f "$DATA/.uninstalling"
fi

log -t SecretoSpace "uninstalled; stock knobs restored"
