//! Give X11 and XWayland both an application identity and an actual ARGB icon.
use minifb::Window;
use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use std::{env, fs, path::PathBuf};
use x11_dl::xlib;

pub fn identify(window: &mut Window) {
    let reader = png::Decoder::new(&include_bytes!("assets/JoltCAD-128.png")[..]);
    if let Ok(mut png) = reader.read_info() {
        let mut bytes = vec![0; png.output_buffer_size()];
        if let Ok(info) = png.next_frame(&mut bytes)
            && info.color_type == png::ColorType::Rgba
        {
            let mut icon = vec![info.width as u64, info.height as u64];
            icon.extend(
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| u32::from_be_bytes([c[3], c[0], c[1], c[2]]) as u64),
            );
            if let Ok(data) = minifb::Icon::try_from(icon.as_slice()) {
                window.set_icon(data)
            }
        }
    }
    let Ok(lib) = xlib::Xlib::open() else { return };
    let Ok(display) = window.display_handle() else {
        return;
    };
    let RawDisplayHandle::Xlib(raw) = display.as_raw() else {
        return;
    };
    let Some(ptr) = raw.display else { return };
    let dpy = ptr.as_ptr().cast();
    let win = window.get_window_handle() as xlib::Window;
    let mut hint = xlib::XClassHint {
        res_name: c"joltcad".as_ptr().cast_mut(),
        res_class: c"JoltCAD".as_ptr().cast_mut(),
    };
    // SAFETY: both handles belong to the same live minifb Xlib window. Xlib
    // copies the null-terminated class strings and UTF-8 property synchronously.
    unsafe {
        (lib.XSetClassHint)(dpy, win, &mut hint);
        let id = b"com.iveezor.JoltCAD";
        let atom = (lib.XInternAtom)(dpy, c"_GTK_APPLICATION_ID".as_ptr(), 0);
        let utf8 = (lib.XInternAtom)(dpy, c"UTF8_STRING".as_ptr(), 0);
        (lib.XChangeProperty)(
            dpy,
            win,
            atom,
            utf8,
            8,
            xlib::PropModeReplace,
            id.as_ptr(),
            id.len() as i32,
        );
        (lib.XFlush)(dpy);
    }
}

pub fn register() -> Result<(), String> {
    if crate::update::build() == 0 || env::var_os("JOLTCAD_NO_DESKTOP").is_some() {
        return Ok(());
    }
    let launcher = crate::update::launcher();
    let Some(base) = launcher.ancestors().nth(3) else {
        return Ok(());
    };
    let script = base.join("joltcad");
    let logo = base.join("docs/icons/JoltCAD.png");
    if !script.is_file() || !logo.is_file() {
        return Ok(());
    }
    let home = env::home_dir().ok_or("No home folder")?;
    let dir = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or(home.join(".local/share"))
        .join("applications");
    let path = dir.join("com.iveezor.JoltCAD.desktop");
    let exec = script.to_str().ok_or("Non-UTF8 install path")?;
    if exec.contains(['\n', '\r']) {
        return Err("Invalid install path".into());
    }
    let mut quoted = exec.replace('\\', r"\\\\").replace('%', "%%");
    for c in ['"', '`', '$'] {
        quoted = quoted.replace(c, &format!(r"\\{c}"));
    }
    let contents = format!(
        "[Desktop Entry]\nType=Application\nName=JoltCAD\nComment=Open the live 3D viewport\nExec=\"{quoted}\"\nIcon={}\nStartupWMClass=JoltCAD\nTerminal=false\nCategories=Graphics;3DGraphics;\nX-JoltCAD-Managed=true\n",
        logo.to_string_lossy().replace('\\', r"\\")
    );
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let replace = match fs::read_to_string(&path) {
        Ok(old) if old == contents || !old.contains("\nX-JoltCAD-Managed=true\n") => return Ok(()),
        Ok(_) => true,
        _ => false,
    };
    crate::session::write_atomic(&path, contents.as_bytes(), replace)
}
