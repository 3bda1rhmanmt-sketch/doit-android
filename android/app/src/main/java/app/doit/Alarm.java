package app.doit;

import android.app.Activity;
import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;

/** Says when a session ends, even after Android has closed the app. */
public class Alarm extends BroadcastReceiver {
    private static final int RUNNING = 1;
    private static final int DONE = 2;

    /**
     * Brings the alarm and the ongoing notification in line with the timer. Times are wall-clock
     * milliseconds: {@code endAt} for a running countdown, {@code startedAt} for a running
     * count-up session, both zero when nothing is running.
     */
    public static void sync(Activity activity, long endAt, long startedAt, String mode) {
        Context context = activity.getApplicationContext();
        NotificationManager notes = context.getSystemService(NotificationManager.class);
        AlarmManager alarms = context.getSystemService(AlarmManager.class);
        channels(context, notes);
        PendingIntent ring = PendingIntent.getBroadcast(context, 0, new Intent(context, Alarm.class),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        alarms.cancel(ring);
        if (endAt == 0 && startedAt == 0) {
            notes.cancel(RUNNING);
            return;
        }
        notes.cancel(DONE);
        if (Build.VERSION.SDK_INT >= 33
                && activity.checkSelfPermission("android.permission.POST_NOTIFICATIONS")
                        != PackageManager.PERMISSION_GRANTED) {
            activity.requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 0);
        }
        if (endAt != 0) {
            // An alarm clock rings on time even while the phone is asleep and saving power.
            AlarmManager.AlarmClockInfo at = new AlarmManager.AlarmClockInfo(endAt, open(context));
            if (Build.VERSION.SDK_INT < 31 || alarms.canScheduleExactAlarms()) {
                alarms.setAlarmClock(at, ring);
            } else {
                alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, endAt, ring);
            }
        }
        Notification.Builder note = new Notification.Builder(context, "running")
                .setSmallIcon(R.drawable.ic_stat)
                .setContentTitle(mode)
                .setContentText(Lang.t(context, "Timer running", "العداد شغال"))
                .setContentIntent(open(context))
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setShowWhen(true)
                .setUsesChronometer(true)
                .setWhen(endAt != 0 ? endAt : startedAt)
                .setChronometerCountDown(endAt != 0);
        // Once the time is up the count must not carry on below zero.
        if (endAt != 0) {
            note.setTimeoutAfter(Math.max(1000, endAt - System.currentTimeMillis()));
        }
        notes.notify(RUNNING, note.build());
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        NotificationManager notes = context.getSystemService(NotificationManager.class);
        channels(context, notes);
        notes.cancel(RUNNING);
        notes.notify(DONE, new Notification.Builder(context, "done")
                .setSmallIcon(R.drawable.ic_stat)
                .setContentTitle(Lang.t(context, "Session done", "خلصت الجلسة"))
                .setContentText(Lang.t(context, "Well done! Take a short break.", "برافو! خد راحة صغيرة."))
                .setCategory(Notification.CATEGORY_ALARM)
                .setContentIntent(open(context))
                .setAutoCancel(true)
                .build());
    }

    private static PendingIntent open(Context context) {
        Intent intent = context.getPackageManager().getLaunchIntentForPackage(context.getPackageName());
        return PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE);
    }

    private static void channels(Context context, NotificationManager notes) {
        notes.createNotificationChannel(
                new NotificationChannel("running", Lang.t(context, "Running timer", "العداد الشغال"), NotificationManager.IMPORTANCE_LOW));
        NotificationChannel done =
                new NotificationChannel("done", Lang.t(context, "Session end", "نهاية الجلسة"), NotificationManager.IMPORTANCE_HIGH);
        done.enableVibration(true);
        done.setVibrationPattern(new long[] {0, 400, 200, 400});
        notes.createNotificationChannel(done);
    }
}
