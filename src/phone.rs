//! What DOIT asks of Android itself.
use crate::{Phone, Session};
use jni::objects::{JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use slint::android::AndroidApp;
use slint::android::android_activity::WindowManagerFlags;

pub struct Android(pub AndroidApp);

impl Android {
    /// Runs one call into the app's own Java. A failure is logged and never takes the app down.
    fn java(&self, name: &str, call: impl FnOnce(&mut JNIEnv, JClass, &JObject) -> jni::errors::Result<()>) {
        // SAFETY: the pointer is the process's Java VM.
        let Ok(vm) = (unsafe { JavaVM::from_raw(self.0.vm_as_ptr().cast()) }) else { return };
        let Ok(mut env) = vm.attach_current_thread() else { return };
        let done = env.with_local_frame(16, |env| {
            // SAFETY: android-activity keeps the activity object alive while the app runs.
            let activity = unsafe { JObject::from_raw(self.0.activity_as_ptr().cast()) };
            // A thread started by Rust only sees Android's own classes, so ask the app's loader.
            let loader = env.call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
            let name = env.new_string(name)?;
            let class = env
                .call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?
                .l()?;
            call(env, JClass::from(class), &activity)
        });
        if let Err(e) = done {
            eprintln!("DOIT {name}: {e}");
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
    }
}

impl Phone for Android {
    fn set_language(&self, arabic: bool) {
        self.java("app.doit.Lang", |env, class, activity| {
            env.call_static_method(
                class,
                "set",
                "(Landroid/content/Context;Z)V",
                &[JValue::Object(activity), JValue::Bool(arabic.into())],
            )?;
            Ok(())
        });
    }

    fn keep_awake(&self, on: bool) {
        let flag = WindowManagerFlags::KEEP_SCREEN_ON;
        let none = WindowManagerFlags::empty();
        let (add, remove) = if on { (flag, none) } else { (none, flag) };
        self.0.set_window_flags(add, remove);
    }

    fn music(&self, command: &str, value: i32) -> String {
        let mut answer = String::new();
        self.java("app.doit.Music", |env, class, activity| {
            let command = env.new_string(command)?;
            let state = env
                .call_static_method(
                    class,
                    "run",
                    "(Landroid/content/Context;Ljava/lang/String;I)Ljava/lang/String;",
                    &[JValue::Object(activity), JValue::Object(&command), JValue::Int(value)],
                )?
                .l()?;
            answer = env.get_string(&JString::from(state))?.into();
            Ok(())
        });
        answer
    }

    fn music_stamp(&self) -> i32 {
        let mut stamp = 0;
        self.java("app.doit.Music", |env, class, _| {
            stamp = env.call_static_method(class, "stamp", "()I", &[])?.i()?;
            Ok(())
        });
        stamp
    }

    fn pick_songs(&self) {
        self.java("app.doit.Pick", |env, class, activity| {
            env.call_static_method(class, "open", "(Landroid/app/Activity;)V", &[JValue::Object(activity)])?;
            Ok(())
        });
    }

    fn announce(&self, session: &Session) {
        self.java("app.doit.Alarm", |env, class, activity| {
            let mode = env.new_string(&session.mode)?;
            env.call_static_method(
                class,
                "sync",
                "(Landroid/app/Activity;JJLjava/lang/String;)V",
                &[
                    JValue::Object(activity),
                    JValue::Long(session.end_at),
                    JValue::Long(session.started_at),
                    JValue::Object(&mode),
                ],
            )?;
            Ok(())
        });
    }
}
