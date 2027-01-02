use ndk::looper::{Poll, ThreadLooper};
use std::{ffi::CString, io::Read, time::Duration};
#[cfg_attr(feature = "thalassa-mukade", ndk_glue::main(ndk_glue = "apk_assets"))]
#[cfg_attr(not(feature = "thalassa-mukade"), ndk_glue::main)]
fn main() {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag(if cfg!(feature = "thalassa") {
                "Thalassa"
            } else {
                "KristekRim"
            }),
    );
    std::panic::set_hook(Box::new(|info| log::error!("Native panic: {info}")));
    #[cfg(feature = "thalassa-mukade")]
    let read = {
        let assets = apk_assets::take();
        move |name: &str| read_asset(assets.as_ref().map_err(Clone::clone)?.manager(), name)
    };
    #[cfg(not(feature = "thalassa-mukade"))]
    let read = |name: &str| read_asset(&ndk_glue::native_activity().asset_manager(), name);
    let looper = ThreadLooper::for_thread().expect("NativeActivity looper");
    let mut destroyed = false;
    let mut alive = || {
        // poll_events reads a blocking pipe: call it only after readiness.
        for _ in 0..128 {
            match looper.poll_once_timeout(Duration::ZERO) {
                Ok(Poll::Event {
                    ident: ndk_glue::NDK_GLUE_LOOPER_EVENT_PIPE_IDENT,
                    ..
                }) => {
                    if ndk_glue::poll_events() == Some(ndk_glue::Event::Destroy) {
                        destroyed = true;
                        return false;
                    }
                }
                Ok(Poll::Event {
                    ident: ndk_glue::NDK_GLUE_LOOPER_INPUT_QUEUE_IDENT,
                    ..
                }) => {
                    if let Some(queue) = ndk_glue::input_queue() {
                        while let Ok(Some(event)) = queue.get_event() {
                            if let Some(event) = queue.pre_dispatch(event) {
                                queue.finish_event(event, false);
                            }
                        }
                    }
                }
                Ok(Poll::Timeout) => break,
                Err(e) => {
                    log::error!("Android event loop: {e}");
                    return false;
                }
                _ => {}
            }
        }
        true
    };
    match crate::xr::run(read, &mut alive) {
        Ok(()) => log::info!("OpenXR session finished"),
        Err(e) => log::error!("OpenXR startup/frame failed: {e}"),
    }
    if !destroyed {
        ndk_glue::native_activity().finish();
    }
}

fn read_asset(manager: &ndk::asset::AssetManager, name: &str) -> Result<Vec<u8>, String> {
    let root = if cfg!(feature = "thalassa") {
        "thalassa"
    } else {
        "rim"
    };
    let name = CString::new(format!("{root}/{name}")).map_err(|e| e.to_string())?;
    let mut asset = manager
        .open(&name)
        .ok_or_else(|| format!("Missing APK asset {name:?}"))?;
    let mut bytes = Vec::new();
    asset.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

#[cfg(feature = "thalassa-mukade")]
mod apk_assets {
    use jni_sys::{jobject, JNIEnv, JavaVM, JNI_EDETACHED, JNI_OK, JNI_VERSION_1_6};
    use ndk::asset::AssetManager;
    use ndk_sys::{AAssetManager_fromJava, ANativeActivity};
    use std::{
        ptr::{null, null_mut, NonNull},
        sync::Mutex,
    };

    static STARTUP: Mutex<Option<Result<RetainedAssets, String>>> = Mutex::new(None);

    pub(super) struct RetainedAssets {
        manager: AssetManager,
        vm: *mut JavaVM,
        global: jobject,
    }

    // The AssetManager is thread-safe. The VM and global reference may cross
    // threads and Drop uses a JNIEnv belonging to the dropping thread.
    unsafe impl Send for RetainedAssets {}
    unsafe impl Sync for RetainedAssets {}

    // Called by the generated ANativeActivity_onCreate before the app thread
    // starts and while Android still owns the Activity and its UI-thread JNIEnv.
    pub(super) unsafe fn init(
        activity: *mut ANativeActivity,
        saved_state: *mut u8,
        saved_state_size: usize,
        main: fn(),
    ) {
        let assets = unsafe { RetainedAssets::new(&*activity) };
        *STARTUP.lock().unwrap() = Some(assets);
        unsafe { ndk_glue::init(activity, saved_state, saved_state_size, main) };
    }

    pub(super) fn take() -> Result<RetainedAssets, String> {
        STARTUP
            .lock()
            .unwrap()
            .take()
            .ok_or("Missing retained APK assets")?
    }

    impl RetainedAssets {
        unsafe fn new(activity: &ANativeActivity) -> Result<Self, String> {
            let env = activity.env;
            // Each object returned by JNI is a UI-thread local until promoted.
            unsafe {
                let jni = &**env;
                let checked = |valid: bool, error: &str| {
                    let thrown = jni.ExceptionCheck.unwrap()(env) != 0;
                    if thrown {
                        jni.ExceptionClear.unwrap()(env);
                    }
                    if thrown || !valid {
                        return Err(error.to_owned());
                    }
                    Ok(())
                };
                let class = jni.GetObjectClass.unwrap()(env, activity.clazz);
                checked(!class.is_null(), "Cannot find the NativeActivity class")?;
                let get_assets = jni.GetMethodID.unwrap()(
                    env,
                    class,
                    c"getAssets".as_ptr(),
                    c"()Landroid/content/res/AssetManager;".as_ptr(),
                );
                jni.DeleteLocalRef.unwrap()(env, class);
                checked(
                    !get_assets.is_null(),
                    "Cannot find NativeActivity.getAssets",
                )?;
                let local = jni.CallObjectMethodA.unwrap()(env, activity.clazz, get_assets, null());
                checked(!local.is_null(), "Cannot get the Java AssetManager")?;
                let global = jni.NewGlobalRef.unwrap()(env, local);
                jni.DeleteLocalRef.unwrap()(env, local);
                checked(!global.is_null(), "Cannot retain the Java AssetManager")?;
                let manager = AAssetManager_fromJava(env, global);
                let manager =
                    match checked(!manager.is_null(), "Cannot open the native AssetManager") {
                        Ok(()) => AssetManager::from_ptr(NonNull::new(manager).unwrap()),
                        Err(error) => {
                            jni.DeleteGlobalRef.unwrap()(env, global);
                            return Err(error);
                        }
                    };
                Ok(Self {
                    manager,
                    vm: activity.vm,
                    global,
                })
            }
        }

        pub(super) fn manager(&self) -> &AssetManager {
            &self.manager
        }
    }

    impl Drop for RetainedAssets {
        fn drop(&mut self) {
            // The final reader releases the global ref after its asset handles
            // have closed. This path does not dereference the NativeActivity.
            unsafe {
                let jni = &**self.vm;
                let mut env = null_mut();
                let status = jni.GetEnv.unwrap()(self.vm, &mut env, JNI_VERSION_1_6);
                let attached_here = status == JNI_EDETACHED;
                let status = if attached_here {
                    jni.AttachCurrentThread.unwrap()(self.vm, &mut env, null_mut())
                } else {
                    status
                };
                if status != JNI_OK || env.is_null() {
                    log::error!(
                        "Cannot release the retained APK AssetManager: JNI status {status}"
                    );
                    return;
                }
                let env = env.cast::<JNIEnv>();
                (**env).DeleteGlobalRef.unwrap()(env, self.global);
                if attached_here {
                    jni.DetachCurrentThread.unwrap()(self.vm);
                }
            }
        }
    }
}
