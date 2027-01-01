package app.doit;

import android.app.Activity;
import android.view.View;
import android.view.inputmethod.InputMethodManager;

/**
 * Moving from one text field to another hides the keyboard and asks for it again at once, and
 * Android drops that second request. Asking once more a moment later brings it back.
 */
public final class Keys {
    private Keys() {}

    public static void show(Activity activity) {
        activity.runOnUiThread(() -> activity.getWindow().getDecorView().postDelayed(() -> {
            View field = activity.getCurrentFocus();
            InputMethodManager keys = activity.getSystemService(InputMethodManager.class);
            if (field != null) {
                boolean taken = keys.showSoftInput(field, 0);
                android.util.Log.i("DOIT", "keys " + field.getClass().getSimpleName() + " active="
                        + keys.isActive(field) + " taken=" + taken);
            } else {
                android.util.Log.i("DOIT", "keys: nothing focused");
            }
        }, 150));
    }
}
