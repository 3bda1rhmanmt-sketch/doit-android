package app.doit;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.media.session.MediaSession;
import android.os.IBinder;

/** Keeps the process alive while a song plays, and shows the notification that controls it. */
public final class MusicService extends Service {
    private static final int ID = 3;

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        if ("toggle".equals(action)) {
            Music.toggle();
        } else if ("next".equals(action)) {
            Music.step(1);
        } else if ("previous".equals(action)) {
            Music.step(-1);
        }
        MediaSession session = Music.session();
        NotificationManager notes = getSystemService(NotificationManager.class);
        notes.createNotificationChannel(
                new NotificationChannel("music", Lang.t(this, "Music", "الموسيقى"), NotificationManager.IMPORTANCE_LOW));
        boolean playing = Music.playing();
        Intent open = getPackageManager().getLaunchIntentForPackage(getPackageName());
        Notification.MediaStyle style = new Notification.MediaStyle().setShowActionsInCompactView(0, 1, 2);
        if (session != null) {
            style.setMediaSession(session.getSessionToken());
        }
        Notification note = new Notification.Builder(this, "music")
                .setSmallIcon(R.drawable.ic_stat)
                .setContentTitle(Music.title())
                .setContentIntent(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
                .setDeleteIntent(send("stop"))
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setOngoing(playing)
                .addAction(button(android.R.drawable.ic_media_previous, Lang.t(this, "Previous", "السابقة"), "previous"))
                .addAction(button(playing ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play,
                        playing ? Lang.t(this, "Pause", "وقّف") : Lang.t(this, "Play", "شغّل"), "toggle"))
                .addAction(button(android.R.drawable.ic_media_next, Lang.t(this, "Next", "التالية"), "next"))
                .setStyle(style)
                .build();
        startForeground(ID, note);
        if ("stop".equals(action)) {
            Music.stop();
        } else if (!playing) {
            // paused: the notification stays but can be swiped away
            stopForeground(STOP_FOREGROUND_DETACH);
        }
        return START_NOT_STICKY;
    }

    private Notification.Action button(int icon, String title, String action) {
        return new Notification.Action.Builder(
                android.graphics.drawable.Icon.createWithResource(this, icon), title, send(action)).build();
    }

    private PendingIntent send(String action) {
        return PendingIntent.getForegroundService(this, 0,
                new Intent(this, MusicService.class).setAction(action), PendingIntent.FLAG_IMMUTABLE);
    }

    @Override
    public void onDestroy() {
        getSystemService(NotificationManager.class).cancel(ID);
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
