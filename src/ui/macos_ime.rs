pub fn sanitize_dictated_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // macOS DictationIM inserts U+FFFC as an inline microphone placeholder.
            '\u{FFFC}' | '\u{007f}' => {}
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\r');
            }
            '\n' => out.push('\r'),
            '\t' => out.push('\t'),
            c if c < ' ' => {}
            _ => out.push(c),
        }
    }
    out
}

#[cfg(not(target_os = "macos"))]
pub fn install(_ctx: &egui::Context) {}

#[cfg(not(target_os = "macos"))]
pub fn set_ime_active(_active: bool) {}

#[cfg(not(target_os = "macos"))]
pub fn take_pending_text() -> Vec<String> {
    Vec::new()
}

#[cfg(not(target_os = "macos"))]
pub fn clear_pending_text() {}

#[cfg(target_os = "macos")]
mod mac {
    use super::sanitize_dictated_text;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Imp, Sel};
    use objc2::{class, msg_send, sel};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{MainThreadMarker, NSPoint, NSRange, NSRect, NSSize, NSString};
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::mem::transmute;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
    use std::sync::{Mutex, OnceLock};

    type SelectedRangeFn = unsafe extern "C-unwind" fn(*mut AnyObject, Sel) -> NSRange;
    type FirstRectFn =
        unsafe extern "C-unwind" fn(*mut AnyObject, Sel, NSRange, *mut NSRange) -> NSRect;
    type KeyDownFn = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);
    type InsertTextFn = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, NSRange);

    static INSTALLED: AtomicBool = AtomicBool::new(false);
    static IME_ACTIVE: AtomicBool = AtomicBool::new(false);
    static EGUI_CTX: OnceLock<egui::Context> = OnceLock::new();
    static PENDING_TEXT: Mutex<Vec<String>> = Mutex::new(Vec::new());

    static ORIG_SELECTED_RANGE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static ORIG_FIRST_RECT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static ORIG_KEY_DOWN: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static ORIG_INSERT_TEXT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

    thread_local! {
        static KEY_DOWN_DEPTH: Cell<u32> = const { Cell::new(0) };
    }

    struct KeyDownGuard;

    impl KeyDownGuard {
        fn enter() -> Self {
            KEY_DOWN_DEPTH.with(|d| d.set(d.get().saturating_add(1)));
            Self
        }
    }

    impl Drop for KeyDownGuard {
        fn drop(&mut self) {
            KEY_DOWN_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
        }
    }

    pub fn install(ctx: &egui::Context) {
        if INSTALLED.load(Ordering::Acquire) {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(mtm);
        let Some(window) = app
            .mainWindow()
            .or_else(|| app.keyWindow())
            .or_else(|| app.windows().firstObject())
        else {
            return;
        };
        let Some(content_view) = window.contentView() else {
            return;
        };

        unsafe {
            let cv_ptr = Retained::as_ptr(&content_view) as *const AnyObject;
            let cls_ptr = objc2::ffi::object_getClass(cv_ptr);
            let Some(cls) = cls_ptr.as_ref() else {
                return;
            };

            let (Some(m_sel), Some(m_rect), Some(m_key), Some(m_ins)) = (
                cls.instance_method(sel!(selectedRange)),
                cls.instance_method(sel!(firstRectForCharacterRange:actualRange:)),
                cls.instance_method(sel!(keyDown:)),
                cls.instance_method(sel!(insertText:replacementRange:)),
            ) else {
                return;
            };

            let _ = EGUI_CTX.set(ctx.clone());

            ORIG_SELECTED_RANGE.store(m_sel.implementation() as *mut c_void, Ordering::Release);
            ORIG_FIRST_RECT.store(m_rect.implementation() as *mut c_void, Ordering::Release);
            ORIG_KEY_DOWN.store(m_key.implementation() as *mut c_void, Ordering::Release);
            ORIG_INSERT_TEXT.store(m_ins.implementation() as *mut c_void, Ordering::Release);

            m_sel.set_implementation(transmute::<*const (), Imp>(
                hooked_selected_range as *const (),
            ));
            m_rect.set_implementation(transmute::<*const (), Imp>(hooked_first_rect as *const ()));
            m_key.set_implementation(transmute::<*const (), Imp>(hooked_key_down as *const ()));
            m_ins.set_implementation(transmute::<*const (), Imp>(
                hooked_insert_text as *const (),
            ));

            INSTALLED.store(true, Ordering::Release);
        }
    }

    pub fn set_ime_active(active: bool) {
        IME_ACTIVE.store(active, Ordering::Release);
    }

    pub fn take_pending_text() -> Vec<String> {
        match PENDING_TEXT.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => Vec::new(),
        }
    }

    pub fn clear_pending_text() {
        if let Ok(mut q) = PENDING_TEXT.lock() {
            q.clear();
        }
    }

    unsafe extern "C-unwind" fn hooked_selected_range(this: *mut AnyObject, cmd: Sel) -> NSRange {
        let orig_ptr = ORIG_SELECTED_RANGE.load(Ordering::Acquire);
        let orig = if !orig_ptr.is_null() {
            let f: SelectedRangeFn = transmute(orig_ptr);
            f(this, cmd)
        } else {
            NSRange::new(usize::MAX, 0)
        };
        // winit returns {NSNotFound, 0}, causing DictationIM to abort with insertion point 0,0.
        if orig.location == usize::MAX && IME_ACTIVE.load(Ordering::Relaxed) {
            let marked: NSRange = msg_send![this, markedRange];
            let loc = if marked.location != usize::MAX {
                marked.length
            } else {
                0
            };
            return NSRange::new(loc, 0);
        }
        orig
    }

    unsafe extern "C-unwind" fn hooked_first_rect(
        this: *mut AnyObject,
        cmd: Sel,
        range: NSRange,
        actual_range: *mut NSRange,
    ) -> NSRect {
        let orig_ptr = ORIG_FIRST_RECT.load(Ordering::Acquire);
        let rect = if !orig_ptr.is_null() {
            let f: FirstRectFn = transmute(orig_ptr);
            f(this, cmd, range, actual_range)
        } else {
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0))
        };
        if !actual_range.is_null() {
            *actual_range = NSRange::new(0, 0);
        }
        if rect.origin.x == 0.0 && rect.origin.y == 0.0 && IME_ACTIVE.load(Ordering::Relaxed) {
            let win: *mut AnyObject = msg_send![this, window];
            if !win.is_null() {
                let frame: NSRect = msg_send![win, frame];
                return NSRect::new(
                    NSPoint::new(frame.origin.x + 80.0, frame.origin.y + 80.0),
                    NSSize::new(8.0, 16.0),
                );
            }
        }
        rect
    }

    unsafe extern "C-unwind" fn hooked_key_down(
        this: *mut AnyObject,
        cmd: Sel,
        event: *mut AnyObject,
    ) {
        let _guard = KeyDownGuard::enter();
        let orig_ptr = ORIG_KEY_DOWN.load(Ordering::Acquire);
        if !orig_ptr.is_null() {
            let f: KeyDownFn = transmute(orig_ptr);
            f(this, cmd, event);
        }
    }

    unsafe extern "C-unwind" fn hooked_insert_text(
        this: *mut AnyObject,
        cmd: Sel,
        string: *mut AnyObject,
        replacement_range: NSRange,
    ) {
        let orig_ptr = ORIG_INSERT_TEXT.load(Ordering::Acquire);
        let call_orig = |this, cmd, string, replacement_range| {
            if !orig_ptr.is_null() {
                let f: InsertTextFn = transmute(orig_ptr);
                f(this, cmd, string, replacement_range);
            }
        };

        // Leave normal keyboard typing and keyboard IME completely untouched.
        if KEY_DOWN_DEPTH.with(|d| d.get() > 0) {
            call_orig(this, cmd, string, replacement_range);
            return;
        }

        let had_marked: bool = msg_send![this, hasMarkedText];
        let raw = if !string.is_null() {
            let is_attr: bool = msg_send![string, isKindOfClass: class!(NSAttributedString)];
            let ns: *const NSString = if is_attr {
                msg_send![string, string]
            } else {
                string as *const NSString
            };
            if !ns.is_null() {
                (&*ns).to_string()
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        call_orig(this, cmd, string, replacement_range);

        let is_control = raw.chars().next().is_some_and(|c| c.is_control());
        if had_marked && !is_control {
            // winit queued Ime::Commit but leaves marked_text dirty outside keyDown:.
            let _: () = msg_send![this, unmarkText];
        } else {
            let clean = sanitize_dictated_text(&raw);
            if !clean.is_empty() {
                if let Ok(mut q) = PENDING_TEXT.lock() {
                    q.push(clean);
                }
                if let Some(ctx) = EGUI_CTX.get() {
                    ctx.request_repaint();
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac::{clear_pending_text, install, set_ime_active, take_pending_text};

#[cfg(test)]
mod tests {
    use super::sanitize_dictated_text;

    #[test]
    fn preserves_thai_and_english_dictation() {
        let input = "สวัสดี hello RepoDeck";
        assert_eq!(sanitize_dictated_text(input), input);
    }

    #[test]
    fn strips_object_replacement_placeholder() {
        assert_eq!(
            sanitize_dictated_text("\u{FFFC}ทดสอบ\u{FFFC} test"),
            "ทดสอบ test"
        );
    }

    #[test]
    fn normalizes_crlf_and_lf_to_cr() {
        assert_eq!(sanitize_dictated_text("line1\r\nline2\nline3"), "line1\rline2\rline3");
    }

    #[test]
    fn drops_stray_control_bytes_while_keeping_tab_and_cr() {
        assert_eq!(
            sanitize_dictated_text("a\x00\x07\x1bb\tc\nd\u{007f}"),
            "ab\tc\rd"
        );
    }
}
