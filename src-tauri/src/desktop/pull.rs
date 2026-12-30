use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::gdk::ffi::GdkEventButton;
use gtk::glib::translate::{ToGlibPtr, ToGlibPtrMut};
use gtk::prelude::*;
use gtk::{gdk, glib};

const LEFT: u32 = 1;

thread_local! {
    static HOOKS: RefCell<Vec<glib::SignalHandlerId>> = const { RefCell::new(Vec::new()) };
}

fn uri(path: &Path) -> Option<String> {
    glib::filename_to_uri(path, None).ok().map(Into::into)
}

fn unhook(from: &impl ObjectExt) {
    for id in HOOKS.take() {
        from.disconnect(id);
    }
}

pub fn start(
    page: &impl IsA<gtk::Widget>,
    files: &[PathBuf],
    picture: &[u8],
    ended: impl Fn(bool) + 'static,
) -> Result<(), String> {
    let uris: Vec<String> = files.iter().filter_map(|f| uri(f)).collect();
    let window = page
        .toplevel()
        .filter(|w| w.is::<gtk::Window>() && !uris.is_empty())
        .ok_or("there is nothing to drag")?;
    unhook(&window);
    let targets = gtk::TargetList::new(&[]);
    targets.add_uri_targets(0);
    let drag = window
        .drag_begin_with_coordinates(
            &targets,
            gdk::DragAction::COPY,
            LEFT.cast_signed(),
            None,
            -1,
            -1,
        )
        .ok_or("the desktop refused it")?;
    let ended = Rc::new(ended);
    let dropped = ended.clone();
    let released = Rc::new(Cell::new(false));
    let release = released.clone();
    drag.connect_drop_performed(move |_, _| {
        release.set(true);
        dropped(false);
    });
    let hooks = vec![
        window.connect_drag_data_get(move |_, _, data, _, _| {
            let list: Vec<&str> = uris.iter().map(String::as_str).collect();
            data.set_uris(&list);
        }),
        window.connect_drag_failed(move |_, _, why| {
            ended(released.get() || why == gtk::DragResult::NoTarget);
            glib::Propagation::Proceed
        }),
        window.connect_drag_end(|w, _| unhook(w)),
    ];
    HOOKS.set(hooks);
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    if loader.write(picture).is_ok()
        && loader.close().is_ok()
        && let Some(icon) = loader.pixbuf()
    {
        drag.drag_set_icon_pixbuf(&icon, 0, 0);
    }
    let_go(page);
    Ok(())
}

fn let_go(page: &impl IsA<gtk::Widget>) {
    let (Some(surface), Some(mouse)) = (
        page.window(),
        page.display().default_seat().and_then(|s| s.pointer()),
    ) else {
        return;
    };
    let mut event = gdk::Event::new(gdk::EventType::ButtonRelease);
    unsafe {
        let raw = ToGlibPtrMut::<*mut gdk::ffi::GdkEvent>::to_glib_none_mut(&mut event)
            .0
            .cast::<GdkEventButton>();
        (*raw).window = surface.to_glib_full();
        (*raw).button = LEFT;
        (*raw).state = gdk::ffi::GDK_BUTTON1_MASK;
        (*raw).x = -1.0;
        (*raw).y = -1.0;
    }
    event.set_device(Some(&mouse));
    page.event(&event);
}
