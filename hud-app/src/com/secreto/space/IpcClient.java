package com.secreto.space;

import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.util.Log;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.OutputStream;

public class IpcClient {
    private static final String TAG = "SecretoIPC";
    private static final String SOCK_PATH = "/data/local/tmp/secreto.sock";

    // A wedged daemon must never hold up HUD telemetry for 30 s. Fast probes
    // use 2 s; normal commands use a still-generous 5 s.
    private static final int DEFAULT_TIMEOUT_MS = 5000;
    private static final int FAST_TIMEOUT_MS = 2000;

    public static String sendCommand(String cmd) {
        return sendCommand(cmd, DEFAULT_TIMEOUT_MS);
    }

    /** Fast foreground/game-list/status probes that must not stall the tick loop. */
    public static String sendFastCommand(String cmd) {
        return sendCommand(cmd, FAST_TIMEOUT_MS);
    }

    public static String sendCommand(String cmd, int timeoutMs) {
        try (LocalSocket socket = new LocalSocket()) {
            socket.connect(new LocalSocketAddress(SOCK_PATH, LocalSocketAddress.Namespace.FILESYSTEM));
            socket.setSoTimeout(timeoutMs > 0 ? timeoutMs : DEFAULT_TIMEOUT_MS);

            OutputStream out = socket.getOutputStream();
            out.write((cmd + "\n").getBytes("UTF-8"));
            out.flush();

            BufferedReader reader = new BufferedReader(new InputStreamReader(socket.getInputStream(), "UTF-8"));
            String line = reader.readLine();
            return line != null ? line.trim() : null;
        } catch (Exception e) {
            Log.w(TAG, "IPC command failed: " + cmd + " (" + e.getMessage() + ")");
            return null;
        }
    }
}
