//! Tramo on Android: the NativeActivity's `android_main`, and what is asked of the Java side
//! (`android/java/.../TramoActivity.java`).
//!
//! The maps, the mods and the copy of OMSI 2 are openOMSI's own, in `openOMSI/` on the shared
//! storage: what is built here is there when the game starts.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use winit::platform::android::EventLoopBuilderExtAndroid;
use winit::platform::android::activity::AndroidApp;

const SHARED: &str = "/storage/emulated/0/openOMSI";

static APP: OnceLock<AndroidApp> = OnceLock::new();

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let _ = APP.set(app.clone());
    let config = app.config();
    let set = |k: &str, v: &Path| unsafe { std::env::set_var(k, v) };
    if let Some(home) = app.internal_data_path() {
        set("HOME", &home);
    }
    let shared = PathBuf::from(SHARED);
    let writable = |d: &Path| {
        let probe = d.join(".tramo-probe");
        std::fs::create_dir_all(d).is_ok() && std::fs::write(&probe, b"").is_ok() && std::fs::remove_file(&probe).is_ok()
    };
    // (no access to the shared storage yet: the app's own folder; TramoActivity starts the
    // app again once access is given)
    let content = if writable(&shared) { shared } else { app.external_data_path().or_else(|| app.internal_data_path()).unwrap_or_default() };
    set("OMSI_CONTENT", &content);
    let omsi = content.join("OMSI 2");
    if omsi.is_dir() {
        set("OMSI_ROOT", &omsi);
    }
    if let Some(lang) = config.language() {
        set("LANG", Path::new(&format!("{lang}_{}", config.country().unwrap_or_default())));
    }
    // (an app is replaced by the system's installer, not by itself)
    set("OPENMAPPER_NO_UPDATE", Path::new("1"));
    crate::logging::init("info,wgpu_core=warn,wgpu_hal=warn,naga=warn");
    log::info!("content folder {}", content.display());
    match winit::event_loop::EventLoop::builder().with_android_app(app).build() {
        Ok(event_loop) => crate::run(event_loop, None),
        Err(e) => log::error!("no event loop: {e}"),
    }
}

/// Call a method of the activity.
fn activity<T>(call: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<T>) -> Option<T> {
    let app = APP.get()?;
    let done = (|| {
        let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
        let mut env = vm.attach_current_thread()?;
        let object = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
        let r = call(&mut env, &object);
        if env.exception_check()? {
            env.exception_describe()?;
            env.exception_clear()?;
        }
        r
    })();
    done.map_err(|e| log::warn!("the activity: {e}")).ok()
}

/// A few words over the window.
pub fn say(text: &str) {
    log::info!("said: {text}");
    activity(|env, a| {
        let s = env.new_string(text)?;
        env.call_method(a, "say", "(Ljava/lang/String;)V", &[(&s).into()])?;
        env.delete_local_ref(s)
    });
}

/// Open the game's own app; false where it is not installed.
pub fn open_game() -> bool {
    activity(|env, a| env.call_method(a, "openGame", "()Z", &[])?.z()).unwrap_or(false)
}

/// How much of the window's lower edge the keyboard on the screen covers (pixels).
pub fn keyboard_height() -> u32 {
    activity(|env, a| env.call_method(a, "keyboardHeight", "()I", &[])?.i()).unwrap_or(0).max(0) as u32
}
