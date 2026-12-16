package com.secreto.space;

import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;
import android.util.Log;
import android.widget.Toast;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Quick Settings tile for Secreto Space.
 *
 * <p>Tap: opens {@link MainActivity} when the secretod daemon answers a
 * {@code ping} over the existing IPC socket; otherwise shows a short toast
 * ("Daemon belum siap"). The tile never runs root commands itself.
 *
 * <p>State: active only when the daemon is reachable AND the HUD master switch
 * ({@code hud_master_prefs} / {@code hud_prefs}, key {@code hud_master_enabled},
 * default true — same lookup as MainActivity) is on. Subtitle shows HUD ON/OFF.
 *
 * <p>All IPC runs off the main thread and is bounded by a short timeout so the
 * QS panel never freezes even if secretod is wedged.
 */
public class QuickTileService extends TileService {
    private static final String TAG = "SecretoQSTile";
    private static final long DAEMON_PING_TIMEOUT_MS = 1200L;
    private static final String PREFS_MASTER = "hud_master_prefs";
    private static final String PREFS_HUD = "hud_prefs";
    private static final String KEY_HUD_MASTER = "hud_master_enabled";

    private ExecutorService pingPool;
    private Handler mainHandler;
    private final AtomicInteger stateGeneration = new AtomicInteger();

    @Override
    public void onCreate() {
        super.onCreate();
        mainHandler = new Handler(Looper.getMainLooper());
        // Cached pool: a slow/hung ping occupies at most one worker and never
        // blocks later refresh or click checks.
        pingPool = Executors.newCachedThreadPool(r -> {
            Thread t = new Thread(r, "secreto-qs-ipc");
            t.setDaemon(true);
            return t;
        });
    }

    @Override
    public void onDestroy() {
        if (pingPool != null) {
            pingPool.shutdownNow();
        }
        super.onDestroy();
    }

    @Override
    public void onTileAdded() {
        super.onTileAdded();
        refreshTile();
    }

    @Override
    public void onStartListening() {
        super.onStartListening();
        refreshTile();
    }

    @Override
    public void onStopListening() {
        // Discard any in-flight refresh result once the panel is gone.
        stateGeneration.incrementAndGet();
        super.onStopListening();
    }

    @Override
    public void onClick() {
        // unlockAndRun is a no-op wrapper when the device is already unlocked,
        // and defers the work until after the user unlocks a secure lockscreen.
        unlockAndRun(this::handleTileClick);
    }

    private void handleTileClick() {
        final ExecutorService pool = pingPool;
        final Handler main = mainHandler;
        if (pool == null || pool.isShutdown() || main == null) {
            return;
        }
        try {
            pool.execute(() -> {
                final boolean daemonAlive = pingDaemon();
                main.post(() -> {
                    if (daemonAlive) {
                        launchMainActivity();
                    } else {
                        try {
                            Toast.makeText(getApplicationContext(),
                                    "Daemon belum siap", Toast.LENGTH_SHORT).show();
                        } catch (Throwable ignored) {}
                    }
                });
            });
        } catch (Throwable t) {
            Log.w(TAG, "click dispatch failed: " + t.getMessage());
        }
    }

    /** Reads HUD master switch exactly like MainActivity.isHudMasterEnabled(). */
    private boolean isHudMasterEnabled() {
        try {
            SharedPreferences master = getSharedPreferences(PREFS_MASTER, Context.MODE_PRIVATE);
            return master.getBoolean(KEY_HUD_MASTER,
                    getSharedPreferences(PREFS_HUD, Context.MODE_PRIVATE)
                            .getBoolean(KEY_HUD_MASTER, true));
        } catch (Throwable t) {
            return true;
        }
    }

    /** Blocking IPC probe; must only be called on a worker thread. */
    private boolean pingDaemon() {
        ExecutorService pool = pingPool;
        if (pool == null || pool.isShutdown()) return false;
        Future<String> future = null;
        try {
            future = pool.submit(() -> IpcClient.sendCommand("ping"));
            String reply = future.get(DAEMON_PING_TIMEOUT_MS, TimeUnit.MILLISECONDS);
            if (reply == null) return false;
            String compact = reply.replace(" ", "");
            return compact.contains("\"status\":\"ok\"");
        } catch (Throwable t) {
            if (future != null) {
                future.cancel(true);
            }
            return false;
        }
    }

    /** Async tile refresh: never touches IPC or prefs on the main thread except the final render. */
    private void refreshTile() {
        final ExecutorService pool = pingPool;
        final Handler main = mainHandler;
        if (pool == null || pool.isShutdown() || main == null) {
            return;
        }
        final int gen = stateGeneration.incrementAndGet();
        final boolean hudOn = isHudMasterEnabled();
        try {
            pool.execute(() -> {
                final boolean daemonAlive = pingDaemon();
                main.post(() -> {
                    if (gen != stateGeneration.get()) return;
                    applyTileState(daemonAlive, hudOn);
                });
            });
        } catch (Throwable t) {
            Log.w(TAG, "refresh dispatch failed: " + t.getMessage());
        }
    }

    private void applyTileState(boolean daemonAlive, boolean hudOn) {
        Tile tile = getQsTile();
        if (tile == null) return;
        try {
            boolean active = daemonAlive && hudOn;
            tile.setState(active ? Tile.STATE_ACTIVE : Tile.STATE_INACTIVE);
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                tile.setLabel(getString(R.string.app_name));
                tile.setSubtitle(hudOn ? "HUD ON" : "HUD OFF");
            }
            // Explicit icon keeps the tile branded on OEM panels that ignore
            // the manifest icon for custom tiles.
            try {
                tile.setIcon(Icon.createWithResource(this, R.drawable.ic_launcher));
            } catch (Throwable ignored) {}
            tile.updateTile();
        } catch (Throwable t) {
            Log.w(TAG, "tile update failed: " + t.getMessage());
        }
    }

    @SuppressWarnings("deprecation")
    private void launchMainActivity() {
        Context ctx = getApplicationContext();
        Intent intent = new Intent();
        intent.setClassName(ctx.getPackageName(), MainActivity.class.getName());
        intent.setAction(Intent.ACTION_MAIN);
        intent.addCategory(Intent.CATEGORY_LAUNCHER);
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK
                | Intent.FLAG_ACTIVITY_SINGLE_TOP
                | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        try {
            if (Build.VERSION.SDK_INT >= 34) {
                // Android 14+: background activity launches must go through a PendingIntent.
                PendingIntent pi = PendingIntent.getActivity(ctx, 0, intent,
                        PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
                startActivityAndCollapse(pi);
            } else {
                startActivityAndCollapse(intent);
            }
        } catch (Throwable t) {
            Log.w(TAG, "startActivityAndCollapse failed: " + t.getMessage());
            try {
                startActivity(intent);
            } catch (Throwable t2) {
                Log.w(TAG, "fallback startActivity failed: " + t2.getMessage());
            }
        }
    }
}
