package app.doit;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.res.AssetFileDescriptor;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.MediaPlayer;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * The background music: the songs that come with DOIT, the ones the user added, and the one
 * player. It lives in the process, not in the screen, so a song goes on with the app closed.
 */
public final class Music {
    private Music() {}

    private static final String[] BUILT_IN = {"Rain.mp3", "Time to Think.mp3"};

    private static Context app;
    private static MediaPlayer player;
    private static MediaSession session;
    private static AudioFocusRequest focus;
    private static boolean listening;
    private static boolean playing;
    private static String current = "";
    private static boolean repeat;
    private static int volume = 60;
    private static volatile int stamp = 1;

    /** Headphones pulled out: silence, not the loudspeaker. */
    private static final BroadcastReceiver NOISY = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            pause();
        }
    };

    /** Goes up on every change, so the screen asks for the details only then. */
    public static int stamp() {
        return stamp;
    }

    static void changed() {
        stamp++;
    }

    /**
     * Carries out one command from the screen and answers with how things are now: a line of
     * "playing, current, repeat, volume", then one line per song: "name, can be deleted".
     */
    public static synchronized String run(Context context, String command, int value) {
        load(context);
        List<String> songs = songs();
        switch (command) {
            case "play":
                if (value >= 0 && value < songs.size()) {
                    start(songs.get(value));
                }
                break;
            case "toggle":
                toggle();
                break;
            case "step":
                step(value);
                break;
            case "repeat":
                repeat = !repeat;
                if (player != null) {
                    player.setLooping(repeat);
                }
                save();
                break;
            case "volume":
                volume = Math.max(0, Math.min(100, volume + value));
                loudness(1f);
                save();
                break;
            case "delete":
                if (value >= 0 && value < songs.size() && !songs.get(value).startsWith("asset:")) {
                    if (songs.get(value).equals(current)) {
                        stop();
                        current = "";
                    }
                    new File(songs.get(value)).delete();
                    songs = songs();
                }
                break;
            case "clear":
                if (!current.startsWith("asset:")) {
                    stop();
                    current = "";
                    save();
                }
                File[] added = folder(app).listFiles();
                if (added != null) {
                    for (File file : added) {
                        file.delete();
                    }
                }
                songs = songs();
                break;
            default:
                break;
        }
        if (!command.isEmpty()) {
            changed();
        }
        StringBuilder out = new StringBuilder()
                .append(playing ? 1 : 0).append('\t').append(songs.indexOf(current)).append('\t')
                .append(repeat ? 1 : 0).append('\t').append(volume);
        for (String song : songs) {
            out.append('\n').append(name(song)).append('\t').append(song.startsWith("asset:") ? 0 : 1);
        }
        return out.toString();
    }

    static File folder(Context context) {
        File folder = new File(context.getFilesDir(), "music");
        folder.mkdirs();
        return folder;
    }

    private static void load(Context context) {
        if (app != null) {
            return;
        }
        app = context.getApplicationContext();
        SharedPreferences saved = app.getSharedPreferences("music", Context.MODE_PRIVATE);
        current = saved.getString("current", "");
        repeat = saved.getBoolean("repeat", false);
        volume = saved.getInt("volume", 60);
    }

    private static void save() {
        app.getSharedPreferences("music", Context.MODE_PRIVATE).edit()
                .putString("current", current).putBoolean("repeat", repeat).putInt("volume", volume)
                .apply();
    }

    private static List<String> songs() {
        List<String> songs = new ArrayList<>();
        for (String name : BUILT_IN) {
            songs.add("asset:" + name);
        }
        File[] added = folder(app).listFiles();
        if (added != null) {
            Arrays.sort(added);
            for (File file : added) {
                if (!file.getName().endsWith(".part")) {
                    songs.add(file.getPath());
                }
            }
        }
        return songs;
    }

    static String name(String song) {
        String name = song.startsWith("asset:") ? song.substring(6) : new File(song).getName();
        int dot = name.lastIndexOf('.');
        if (dot > 0) {
            name = name.substring(0, dot);
        }
        return name.replace('_', ' ').replace('\t', ' ').replace('\n', ' ');
    }

    static synchronized boolean playing() {
        return playing;
    }

    static synchronized String title() {
        return current.isEmpty() ? "DOIT" : name(current);
    }

    static synchronized MediaSession session() {
        return session;
    }

    private static void start(String song) {
        release();
        MediaPlayer next = new MediaPlayer();
        try {
            next.setAudioAttributes(attributes());
            if (song.startsWith("asset:")) {
                try (AssetFileDescriptor file = app.getAssets().openFd("music/" + song.substring(6))) {
                    next.setDataSource(file.getFileDescriptor(), file.getStartOffset(), file.getLength());
                }
            } else {
                next.setDataSource(song);
            }
            next.prepare();
        } catch (Exception e) {
            android.util.Log.w("DOIT", "cannot play " + song, e);
            next.release();
            playing = false;
            show();
            return;
        }
        next.setLooping(repeat);
        next.setOnCompletionListener(done -> {
            synchronized (Music.class) {
                step(1);
                changed();
            }
        });
        player = next;
        current = song;
        save();
        resume();
    }

    static synchronized void toggle() {
        if (playing) {
            pause();
        } else if (player != null) {
            resume();
        } else {
            List<String> songs = songs();
            start(songs.contains(current) ? current : songs.get(0));
        }
    }

    static synchronized void step(int by) {
        List<String> songs = songs();
        int at = songs.indexOf(current);
        int next = at < 0 ? 0 : Math.floorMod(at + by, songs.size());
        start(songs.get(next));
        changed();
    }

    private static void resume() {
        if (player == null || !takeFocus()) {
            return;
        }
        loudness(1f);
        player.start();
        playing = true;
        if (!listening) {
            app.registerReceiver(NOISY, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY));
            listening = true;
        }
        show();
        changed();
    }

    static synchronized void pause() {
        if (!playing) {
            return;
        }
        player.pause();
        playing = false;
        show();
        changed();
    }

    /** Stops for good and takes the notification away. */
    static synchronized void stop() {
        release();
        if (listening) {
            app.unregisterReceiver(NOISY);
            listening = false;
        }
        if (focus != null) {
            app.getSystemService(AudioManager.class).abandonAudioFocusRequest(focus);
            focus = null;
        }
        if (session != null) {
            session.release();
            session = null;
        }
        app.stopService(new Intent(app, MusicService.class));
        changed();
    }

    private static void release() {
        if (player != null) {
            player.release();
            player = null;
        }
        playing = false;
    }

    private static void loudness(float share) {
        if (player != null) {
            // squared: equal steps then sound about equal
            float level = volume / 100f;
            player.setVolume(level * level * share, level * level * share);
        }
    }

    private static AudioAttributes attributes() {
        return new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build();
    }

    private static boolean takeFocus() {
        if (focus == null) {
            focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                    .setAudioAttributes(attributes())
                    // a call or another player takes over: pause, and let the user start again
                    .setOnAudioFocusChangeListener(change -> {
                        synchronized (Music.class) {
                            if (change == AudioManager.AUDIOFOCUS_LOSS
                                    || change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
                                pause();
                            }
                        }
                    })
                    .build();
        }
        return app.getSystemService(AudioManager.class).requestAudioFocus(focus)
                == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
    }

    /** Lock screen, headset buttons and the notification all follow the player. */
    private static void show() {
        if (session == null) {
            session = new MediaSession(app, "DOIT");
            session.setCallback(new MediaSession.Callback() {
                @Override
                public void onPlay() {
                    if (!playing()) {
                        Music.toggle();
                    }
                }

                @Override
                public void onPause() {
                    Music.pause();
                }

                @Override
                public void onSkipToNext() {
                    Music.step(1);
                }

                @Override
                public void onSkipToPrevious() {
                    Music.step(-1);
                }

                @Override
                public void onStop() {
                    Music.stop();
                }
            }, new android.os.Handler(android.os.Looper.getMainLooper()));
            session.setActive(true);
        }
        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title())
                .putString(MediaMetadata.METADATA_KEY_ARTIST, "DOIT")
                .build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
                        | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_STOP
                        | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS)
                .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED,
                        PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1f)
                .build());
        try {
            app.startForegroundService(new Intent(app, MusicService.class));
        } catch (RuntimeException e) {
            // Android refuses this from the background now and then; the music itself goes on
            android.util.Log.w("DOIT", "no music notification", e);
        }
    }
}
