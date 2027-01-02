#!/usr/bin/env bash
# Install on the emulator, open, and keep a picture and the app's log.
set -eu
mkdir -p out
adb install android/app/build/outputs/apk/release/app-release.apk
adb logcat -c
adb shell am start -W -n app.doit/android.app.NativeActivity
sleep 15
adb exec-out screencap -p > out/screen.png
# Leave with Back and open again: the app must come up a second time, not crash.
adb shell input keyevent KEYCODE_BACK
sleep 3
adb shell am start -n app.doit/android.app.NativeActivity
sleep 8
adb exec-out screencap -p > out/reopen.png
# Use it a little: open the tasks tab, type a task, add it.
adb shell input tap 667 1694
sleep 2
# Twice: the second proves the field really was emptied after the first.
for word in first second; do
  adb shell input tap 650 305
  sleep 6
  adb shell input text "$word"
  sleep 2
  adb shell input tap 110 305
  sleep 4
done
adb exec-out screencap -p > out/tasks.png
# Finish one task, then look at the statistics.
adb shell input tap 960 425
sleep 2
adb shell input tap 163 1694
sleep 4
adb exec-out screencap -p > out/stats.png
adb shell input swipe 540 1400 540 400 400
sleep 4
adb exec-out screencap -p > out/stats2.png
# A note: create, write in the title and the body, then the phone's Back button.
shown() { echo "$1 $(adb shell dumpsys input_method | grep -o 'mInputShown=[a-z]*' | head -1)" >> out/keyboard.txt; }
adb shell input tap 415 1694
sleep 2
adb shell input tap 110 305
sleep 3
adb shell input tap 540 291
sleep 6
shown title
adb exec-out screencap -p > out/kb.png
# Nothing typed yet: does moving between the two fields keep the keyboard?
adb shell input tap 540 640
sleep 6
shown to-body-untyped
adb exec-out screencap -p > out/untyped.png
adb shell input tap 540 291
sleep 6
shown to-title-untyped
adb shell input text title
sleep 2
adb shell input tap 540 640
sleep 6
shown body
adb shell input text hello
sleep 3
adb exec-out screencap -p > out/note.png
# Back closes the keyboard, a second tap in the same field must bring it back.
adb shell input keyevent KEYCODE_BACK
sleep 3
shown closed
adb shell input tap 540 640
sleep 6
shown again
adb shell input keyevent KEYCODE_BACK
sleep 3
adb shell input keyevent KEYCODE_BACK
sleep 3
shown after-back
adb exec-out screencap -p > out/back.png
adb shell input keyevent KEYCODE_BACK
sleep 3
adb exec-out screencap -p > out/notes.png
# Back may have closed the app by now: open it again for the timer.
adb shell am start -n app.doit/android.app.NativeActivity
sleep 8

# A one-minute session, then the app is closed: the notification and the alarm must remain.
adb shell input tap 919 1694
sleep 2
for i in 1 2 3 4 5 6 7 8; do adb shell input tap 324 1440; sleep 1; done
adb shell input tap 540 1240
sleep 3
adb shell input keyevent KEYCODE_HOME
sleep 2
adb shell am kill app.doit
adb shell cmd statusbar expand-notifications
sleep 3
adb exec-out screencap -p > out/running.png
sleep 70
adb shell pidof app.doit > out/pid.txt || echo closed > out/pid.txt
adb exec-out screencap -p > out/done.png
# Music: the page, playing with the app in the background, and adding a song.
adb push android/app/src/main/assets/music/Rain.mp3 /sdcard/Download/mysong.mp3
adb shell am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d file:///sdcard/Download/mysong.mp3
adb shell cmd statusbar collapse
adb shell am start -n app.doit/android.app.NativeActivity
sleep 5
adb shell input tap 271 145
sleep 4
adb exec-out screencap -p > out/music.png
adb shell input tap 540 455
sleep 4
adb shell input keyevent KEYCODE_HOME
sleep 3
adb shell dumpsys audio | grep -E 'u/pid:|state:' | head -20 > out/audio.txt
adb shell dumpsys activity services app.doit | grep -E 'ServiceRecord|isForeground' >> out/audio.txt
adb shell cmd statusbar expand-notifications
sleep 3
adb exec-out screencap -p > out/playing.png
adb shell cmd statusbar collapse
adb shell am start -n app.doit/android.app.NativeActivity
sleep 4
adb shell input tap 240 876
sleep 6
adb exec-out screencap -p > out/pick.png
# taps the middle of the first thing on screen matching a pattern
press() {
  adb shell uiautomator dump /sdcard/ui.xml >/dev/null
  set -- $(adb shell cat /sdcard/ui.xml | tr '>' '\n' | grep -E "$1" | head -1 | grep -o 'bounds="[^"]*"' | grep -o '[0-9]*' | tr '\n' ' ')
  [ $# -eq 4 ] && adb shell input tap $((($1 + $3) / 2)) $((($2 + $4) / 2))
  sleep 4
}
# nothing is "recent" on a fresh emulator: go to the downloads
press 'content-desc="Show roots"' || true
press 'text="Downloads"' || true
sleep 4
press 'text="mysong' || true
adb shell dumpsys activity activities | grep mResumedActivity >> out/audio.txt || true
adb shell input swipe 250 900 250 900 1200; sleep 5
# a picker for several files waits for its own confirm button
press 'text="(Open|Select|OPEN|SELECT)"' || true
sleep 5
adb exec-out screencap -p > out/added.png
adb shell run-as app.doit ls files/music >> out/audio.txt 2>&1 || true
adb shell dumpsys activity activities | grep mResumedActivity >> out/audio.txt || true
adb shell cat /sdcard/ui.xml | tr '>' '\n' | grep mysong >> out/audio.txt || true
# Settings: name a mode, switch to English, and check that it survives a restart.
adb shell am force-stop app.doit
adb shell am start -n app.doit/android.app.NativeActivity
sleep 8
adb shell input tap 105 145
sleep 4
adb exec-out screencap -p > out/settings.png
adb shell input tap 814 916
sleep 6
adb shell input text deep
sleep 3
adb exec-out screencap -p > out/settings_kb.png
adb shell input keyevent KEYCODE_BACK
sleep 3
# the keyboard scrolled the page: back to the top first
adb shell input swipe 540 600 540 1600 300
sleep 3
adb shell input tap 215 444
sleep 4
adb exec-out screencap -p > out/settings_en.png
adb shell am force-stop app.doit
adb shell am start -n app.doit/android.app.NativeActivity
sleep 8
adb exec-out screencap -p > out/timer_en.png
adb logcat -d | grep -iE 'doit|slint|fatal|panic|AndroidRuntime' | tail -150 > out/log.txt || true
