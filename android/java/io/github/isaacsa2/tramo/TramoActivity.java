package io.github.isaacsa2.tramo;

import android.Manifest;
import android.app.NativeActivity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.Settings;
import android.view.View;
import android.view.WindowInsets;
import android.widget.Toast;

/**
 * Tramo's activity: the editor itself is native code (libtramo.so, run by NativeActivity).
 * This adds the whole screen, the access to openOMSI's folder on the shared storage, short
 * messages, and how high the keyboard stands.
 */
public class TramoActivity extends NativeActivity {
    private boolean asked = false;
    private static volatile int keyboard = 0;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        final View decor = getWindow().getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
            decor.setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
                @Override
                public WindowInsets onApplyWindowInsets(View v, WindowInsets insets) {
                    keyboard = insets.getInsets(WindowInsets.Type.ime()).bottom;
                    return v.onApplyWindowInsets(insets);
                }
            });
        } else {
            decor.getViewTreeObserver().addOnGlobalLayoutListener(() -> {
                Rect seen = new Rect();
                decor.getWindowVisibleDisplayFrame(seen);
                int covered = decor.getHeight() - seen.bottom;
                // (less than that is the system's bar, not a keyboard)
                keyboard = covered > decor.getHeight() / 6 ? covered : 0;
            });
        }
        wholeScreen();
        askForStorage();
    }

    @Override
    protected void onResume() {
        super.onResume();
        // (back from the settings with access given: the maps are read at the start)
        if (asked && hasStorage()) {
            startActivity(Intent.makeRestartActivityTask(getComponentName()));
            Runtime.getRuntime().exit(0);
        }
    }

    /** The native side opens its window once a process: an activity opened again begins anew
     *  (what was not saved was kept when the window went, and is offered back). */
    @Override
    protected void onDestroy() {
        Runtime.getRuntime().exit(0);
    }

    @Override
    public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(request, permissions, results);
        onResume();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            wholeScreen();
        }
    }

    @SuppressWarnings("deprecation")
    private void wholeScreen() {
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                | View.SYSTEM_UI_FLAG_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
    }

    private boolean hasStorage() {
        if (Build.VERSION.SDK_INT >= 30) {
            return Environment.isExternalStorageManager();
        }
        return checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED;
    }

    /** A map is thousands of small files read by their path: only this access allows it. */
    private void askForStorage() {
        if (hasStorage()) {
            return;
        }
        asked = true;
        if (Build.VERSION.SDK_INT >= 30) {
            try {
                startActivity(new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + getPackageName())));
            } catch (Exception e) {
                try {
                    startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
                } catch (Exception ignored) {
                }
            }
        } else {
            requestPermissions(new String[] {Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE}, 1);
        }
    }

    public void say(final String text) {
        runOnUiThread(() -> Toast.makeText(this, text, Toast.LENGTH_LONG).show());
    }

    /** Open the game, where it is installed. */
    public boolean openGame() {
        Intent game = getPackageManager().getLaunchIntentForPackage("org.openomsi.game");
        if (game == null) {
            return false;
        }
        startActivity(game);
        return true;
    }

    public int keyboardHeight() {
        return keyboard;
    }
}
