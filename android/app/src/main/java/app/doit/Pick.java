package app.doit;

import android.app.Activity;
import android.content.ClipData;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.widget.Toast;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

/** An invisible screen that asks for songs and copies the chosen ones into DOIT. */
public final class Pick extends Activity {
    public static void open(Activity from) {
        from.runOnUiThread(() -> from.startActivity(new Intent(from, Pick.class)));
    }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        if (saved != null) {
            return;
        }
        Intent ask = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("audio/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        try {
            startActivityForResult(ask, 1);
        } catch (android.content.ActivityNotFoundException e) {
            Toast.makeText(this, Lang.t(this, "No app to pick files with", "مفيش تطبيق لاختيار الملفات"), Toast.LENGTH_LONG).show();
            finish();
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        List<Uri> chosen = new ArrayList<>();
        if (result == RESULT_OK && data != null) {
            ClipData many = data.getClipData();
            if (many != null) {
                for (int i = 0; i < many.getItemCount(); i++) {
                    chosen.add(many.getItemAt(i).getUri());
                }
            } else if (data.getData() != null) {
                chosen.add(data.getData());
            }
        }
        // copying can take a while: keep it off the screen's thread, and keep this screen
        // (which holds the permission to read the files) until it is done
        new Thread(() -> {
            int failed = 0;
            for (Uri song : chosen) {
                failed += copy(song) ? 0 : 1;
                Music.changed();
            }
            int lost = failed;
            runOnUiThread(() -> {
                if (lost > 0) {
                    Toast.makeText(this, Lang.t(this, "Could not add " + lost + " file(s)", "مقدرتش أضيف " + lost + " من الملفات"), Toast.LENGTH_LONG).show();
                }
                finish();
            });
        }).start();
    }

    private boolean copy(Uri song) {
        File part = null;
        try {
            String name = "song.mp3";
            try (Cursor row = getContentResolver().query(song, new String[] {OpenableColumns.DISPLAY_NAME},
                    null, null, null)) {
                if (row != null && row.moveToFirst() && row.getString(0) != null) {
                    name = row.getString(0).replace('/', ' ');
                }
            }
            if (name.length() > 80) {
                name = name.substring(name.length() - 80);
            }
            File target = new File(Music.folder(this), name);
            part = new File(Music.folder(this), name + ".part");
            try (InputStream in = getContentResolver().openInputStream(song);
                    OutputStream out = new FileOutputStream(part)) {
                byte[] buffer = new byte[64 * 1024];
                for (int n; (n = in.read(buffer)) > 0; ) {
                    out.write(buffer, 0, n);
                }
            }
            // the same name again replaces the old copy instead of piling up
            return part.renameTo(target);
        } catch (Exception e) {
            android.util.Log.w("DOIT", "cannot add a song", e);
            if (part != null) {
                part.delete();
            }
            return false;
        }
    }
}
