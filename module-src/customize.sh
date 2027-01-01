SKIPUNZIP=0

DEVICE="$(getprop ro.product.device)"
MODEL="$(getprop ro.product.model)"

if [ "$DEVICE" != "a50" ]; then
    abort "! Secreto Space is built for Galaxy A50 only (detected ${MODEL:-unknown} / ${DEVICE:-unknown}). Installation aborted."
fi

# Detect root manager for clear install feedback
if [ -d /data/adb/ksu ]; then
    ROOTER="KernelSU"
elif [ -d /data/adb/magisk ]; then
    ROOTER="Magisk"
elif [ -d /data/adb/ap ]; then
    ROOTER="APatch"
else
    ROOTER="unknown (generic su)"
fi

MODULE_VERSION="$(sed -n 's/^version=//p' "$MODPATH/module.prop" 2>/dev/null | head -n 1)"
[ -n "$MODULE_VERSION" ] || MODULE_VERSION="unknown"

ui_print "****************************************"
ui_print "*  Secreto Space ${MODULE_VERSION}"
ui_print "*    by nangningtung                   *"
ui_print "*    Galaxy A50 - Exynos 9610 only     *"
ui_print "****************************************"
ui_print "- Root manager: ${ROOTER}"

# Set permissions
set_perm_recursive "$MODPATH/bin" 0 0 0755 0755
set_perm_recursive "$MODPATH/webroot" 0 0 0755 0644
set_perm "$MODPATH/service.sh" 0 0 0755
set_perm "$MODPATH/uninstall.sh" 0 0 0755

# Data dir for runtime state. The old in-process HUD (Zygisk) experiment was
# removed from the repo; the daemon no longer exposes the hud_inproc bridge.
mkdir -p /data/adb/secreto_space

# Migrate data from FrameBoost 2.x, then retire the old module.
OLD_DATA=/data/adb/a50_frameboost
NEW_DATA=/data/adb/secreto_space
mkdir -p "$NEW_DATA"
chmod 755 "$NEW_DATA"
OLD_DATA_OK=1

if [ -d "$OLD_DATA" ]; then
    ui_print "- Migrating data from the old module"
    for f in "$OLD_DATA"/*; do
        [ -f "$f" ] || continue
        name=$(basename "$f")
        if [ -f "$NEW_DATA/$name" ]; then
            continue
        fi
        if cp -f "$f" "$NEW_DATA/$name" 2>/dev/null && { [ -s "$NEW_DATA/$name" ] || [ ! -s "$f" ]; }; then
            ui_print "  migrated $name"
        else
            rm -f "$NEW_DATA/$name"
            ui_print "! Failed to migrate $name; keeping old data"
            OLD_DATA_OK=0
        fi
    done
    if [ "$OLD_DATA_OK" = "1" ]; then
        rm -rf "$OLD_DATA"
    else
        ui_print "! Old data left in place for manual recovery"
    fi
fi

# Install the APK as a normal user app. The module ships no system/ payload on
# purpose: anything mounted over /system leaves KernelSU (or a metamodule such
# as Hybrid Mount) with a live mount whose source directory disappears when
# KernelSU deletes the module during post-fs-data. On this device that left
# PackageManagerService without a running 'package' service and the boot hung on
# the logo, so the APK no longer goes into system/priv-app.
if [ -f "$MODPATH/SecretoSpace.apk" ]; then
    ui_print "- Installing Secreto Space (user app)"
    pm uninstall com.a50.frameboost.hud >/dev/null 2>&1 || true
    if ! pm install -r -d -g "$MODPATH/SecretoSpace.apk"; then
        # A stale debug signature from an older build blocks -r updates; fall
        # back to a clean install (user data for the HUD app is disposable).
        ui_print "! Update failed (likely signature change); clean reinstall"
        pm uninstall com.secreto.space >/dev/null 2>&1 || true
        pm install -d -g "$MODPATH/SecretoSpace.apk" || {
            ui_print "! ERROR: APK install failed (pm install returned non-zero)"
            abort "! Secreto Space APK installation failed. Check the APK and device storage, then flash again."
        }
    fi
    appops set com.secreto.space SYSTEM_ALERT_WINDOW allow >/dev/null 2>&1 || true
    cmd deviceidle whitelist +com.secreto.space >/dev/null 2>&1 || true
fi

# Retire the old brand: restore stock, then remove the module directory.
if [ -f /data/adb/modules/a50_frameboost/uninstall.sh ]; then
    sh /data/adb/modules/a50_frameboost/uninstall.sh >/dev/null 2>&1
fi
if [ -d /data/adb/modules/a50_frameboost ]; then
    rm -rf /data/adb/modules/a50_frameboost
fi
rm -f /data/local/tmp/frameboost.sock
rm -f /data/local/tmp/frameboost-snapshot.json
rm -f /data/local/tmp/frameboostd.log

ui_print "- Daemon: native Rust ARM64"
ui_print "- App: Secreto Space launcher"
ui_print "- Overlay: real-time in-game HUD"
ui_print "- Done. Open Secreto Space from your launcher"
