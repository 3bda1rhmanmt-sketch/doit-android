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
adb shell input tap 300 1690
sleep 2
adb shell input tap 650 305
sleep 3
adb shell input text buymilk
# The + button, while the keyboard still holds the word as unfinished.
adb shell input tap 110 305
sleep 3
adb exec-out screencap -p > out/tasks.png
adb logcat -d | grep -iE 'doit|slint|fatal|panic' | tail -100 > out/log.txt || true
