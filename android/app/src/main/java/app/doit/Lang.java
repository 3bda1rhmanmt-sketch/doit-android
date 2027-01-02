package app.doit;

import android.content.Context;

/** The language chosen in DOIT, remembered for what is written while the app is closed. */
public final class Lang {
    private Lang() {}

    public static void set(Context context, boolean arabic) {
        context.getSharedPreferences("ui", Context.MODE_PRIVATE).edit().putBoolean("arabic", arabic).apply();
    }

    static String t(Context context, String en, String ar) {
        return context.getSharedPreferences("ui", Context.MODE_PRIVATE).getBoolean("arabic", true) ? ar : en;
    }
}
