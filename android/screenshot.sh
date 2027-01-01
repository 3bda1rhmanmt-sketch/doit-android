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
adb shell input tap 540 1694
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
# A note: create, write, and come back with the phone's Back button (first closes the keyboard).
adb shell input tap 212 1694
sleep 2
adb shell input tap 110 305
sleep 3
adb shell input tap 540 291
sleep 6
adb shell input text title
sleep 2
adb shell input tap 540 640
sleep 3
adb shell input text hello
sleep 3
adb exec-out screencap -p > out/note.png
adb shell input keyevent KEYCODE_BACK
sleep 2
adb shell input keyevent KEYCODE_BACK
sleep 3
adb exec-out screencap -p > out/notes.png

# A one-minute session, then the app is closed: the notification and the alarm must remain.
adb shell input tap 868 1694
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
adb logcat -d | grep -iE 'doit|slint|fatal|panic|AndroidRuntime' | tail -100 > out/log.txt || true
