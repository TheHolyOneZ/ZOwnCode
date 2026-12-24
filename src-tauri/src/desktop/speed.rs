#[cfg(target_os = "linux")]
pub fn match_the_display(window: &tauri::WebviewWindow) {
    use std::ffi::{CStr, c_char, c_int, c_void};

    use gtk::glib::object::ObjectType;

    type Settings = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
    type All = unsafe extern "C" fn() -> *mut c_void;
    type Length = unsafe extern "C" fn(*mut c_void) -> usize;
    type Get = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
    type Name = unsafe extern "C" fn(*mut c_void) -> *const c_char;
    type Switch = unsafe extern "C" fn(*mut c_void, *mut c_void, c_int);
    type Unref = unsafe extern "C" fn(*mut c_void);

    unsafe fn find<T: Copy>(name: &CStr) -> Option<T> {
        const { assert!(size_of::<T>() == size_of::<*mut c_void>()) };
        let found = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
        (!found.is_null()).then(|| unsafe { std::mem::transmute_copy(&found) })
    }

    if std::env::var_os("ZOWNCODE_60HZ").is_some() {
        return;
    }
    let done = window.with_webview(|view| {
        let view = view.inner();
        let changed = unsafe {
            (|| {
                let settings = find::<Settings>(c"webkit_web_view_get_settings")?;
                let all = find::<All>(c"webkit_settings_get_all_features")?;
                let length = find::<Length>(c"webkit_feature_list_get_length")?;
                let get = find::<Get>(c"webkit_feature_list_get")?;
                let name = find::<Name>(c"webkit_feature_get_identifier")?;
                let switch = find::<Switch>(c"webkit_settings_set_feature_enabled")?;
                let unref = find::<Unref>(c"webkit_feature_list_unref")?;
                let settings = settings(view.as_ptr().cast());
                let list = all();
                if settings.is_null() || list.is_null() {
                    return None;
                }
                let slow = (0..length(list)).map(|i| get(list, i)).find(|f| {
                    let name = name(*f);
                    !name.is_null()
                        && CStr::from_ptr(name)
                            .to_bytes()
                            .starts_with(b"PreferPageRenderingUpdatesNear60FPS")
                });
                if let Some(feature) = slow {
                    switch(settings, feature, 0);
                }
                unref(list);
                slow.map(|_| ())
            })()
        };
        if changed.is_none() {
            log::debug!("this WebKit always draws at 60 Hz");
        }
    });
    if let Err(e) = done {
        log::debug!("the display's own speed isn't used: {e}");
    }
}

#[cfg(not(target_os = "linux"))]
pub fn match_the_display(_window: &tauri::WebviewWindow) {}
