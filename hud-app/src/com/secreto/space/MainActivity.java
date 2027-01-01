package com.secreto.space;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

public class MainActivity extends Activity {
    private WebView webView;
    private WebAppInterface bridge;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        // Stock GSI light system bars
        Window window = getWindow();
        window.clearFlags(WindowManager.LayoutParams.FLAG_TRANSLUCENT_STATUS);
        window.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
        window.setStatusBarColor(Color.parseColor("#101114"));
        window.setNavigationBarColor(Color.parseColor("#101114"));
        window.getDecorView().setSystemUiVisibility(0);

        setContentView(R.layout.activity_main);

        webView = findViewById(R.id.webview);
        bridge = new WebAppInterface(this);

        WebSettings settings = webView.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(true);
        settings.setAllowContentAccess(false);
        settings.setAllowFileAccessFromFileURLs(false);
        settings.setAllowUniversalAccessFromFileURLs(false);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        settings.setDisplayZoomControls(false);
        settings.setSupportZoom(false);

        webView.setBackgroundColor(Color.parseColor("#101114"));
        boolean debuggable = (getApplicationInfo().flags
                & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0;
        if (debuggable) WebView.setWebContentsDebuggingEnabled(true);
        webView.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onConsoleMessage(android.webkit.ConsoleMessage cm) {
                android.util.Log.d("WebConsole", cm.message() + " (" + cm.sourceId() + ":" + cm.lineNumber() + ")");
                return true;
            }
        });
        webView.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, String url) {
                if (url == null) return true;
                if (url.startsWith("file:///android_asset/webroot/")) return false;
                if (url.startsWith("http://") || url.startsWith("https://")) {
                    try {
                        Intent i = new Intent(Intent.ACTION_VIEW, android.net.Uri.parse(url));
                        startActivity(i);
                    } catch (Exception ignored) {}
                }
                return true;
            }
        });

        webView.addJavascriptInterface(bridge, "_nativeBridge");
        // Load onboarding first; it self-redirects to index.html when already done.
        webView.loadUrl("file:///android_asset/webroot/onboarding.html");

        // Auto-start HUD background service if overlay permission already granted
        if (Settings.canDrawOverlays(this)
                && isHudMasterEnabled()) {
            if (!OverlayService.isRunning(this)) {
                Intent hudIntent = new Intent(this, OverlayService.class);
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    startForegroundService(hudIntent);
                } else {
                    startService(hudIntent);
                }
            }
        }

        // Runtime notification permission for the foreground HUD service.
        if (Build.VERSION.SDK_INT >= 33
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 1001);
        }
    }

    private boolean isHudMasterEnabled() {
        // Master switch lives in its own prefs file because OverlayService now
        // runs in a separate :overlay process; writing the shared hud_prefs
        // file from both processes could drop the other process's keys.
        return getSharedPreferences("hud_master_prefs", MODE_PRIVATE)
                .getBoolean("hud_master_enabled",
                        getSharedPreferences("hud_prefs", MODE_PRIVATE)
                                .getBoolean("hud_master_enabled", true));
    }

    @Override
    protected void onStart() {
        super.onStart();
        if (webView != null) {
            webView.onResume();
            webView.resumeTimers();
        }
    }

    @Override
    protected void onStop() {
        super.onStop();
        // Freeze the console WebView while a game is in front: it is the
        // biggest memory consumer in the app and LMK pressure during games
        // used to kill the whole process.
        if (webView != null) {
            webView.onPause();
            webView.pauseTimers();
        }
    }

    @Override
    protected void onDestroy() {
        if (webView != null) {
            try {
                webView.stopLoading();
                webView.removeJavascriptInterface("_nativeBridge");
                webView.setWebViewClient(new WebViewClient());
                webView.destroy();
            } catch (Throwable ignored) {}
            webView = null;
        }
        super.onDestroy();
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (webView != null) {
            webView.evaluateJavascript("if (typeof updateHudToggleState === 'function') updateHudToggleState();", null);
        }
    }

    @Override
    public void onBackPressed() {
        if (webView != null && webView.canGoBack()) {
            webView.goBack();
        } else {
            // Keep app alive in background when returning to launcher
            moveTaskToBack(true);
        }
    }
}
