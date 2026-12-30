use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewportMode {
    #[default]
    Desktop,
    Mobile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickedElement {
    pub url: String,
    pub selector: String,
    pub tag: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub text: String,
    pub rect: Option<[i32; 4]>,
    pub html: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebPreviewEvent {
    Picked(PickedElement),
    PickerCancelled,
    UrlChanged(String),
}

pub struct WebPreviewState {
    pub active: bool,
    pub url_input: String,
    pub current_url: String,
    pub viewport: ViewportMode,
    pub picking: bool,
    pub last_picked_summary: Option<String>,
    pub error: Option<String>,
    pub req_navigate: Option<String>,
    pub req_reload: bool,
    pub req_back: bool,
    pub req_forward: bool,
    pub req_toggle_pick: bool,
    pub req_close: bool,
    pub stage_rect: Option<egui::Rect>,
    pub file_mtime: Option<SystemTime>,
}

impl Default for WebPreviewState {
    fn default() -> Self {
        Self {
            active: false,
            url_input: "http://localhost:3000".to_string(),
            current_url: String::new(),
            viewport: ViewportMode::Desktop,
            picking: false,
            last_picked_summary: None,
            error: None,
            req_navigate: None,
            req_reload: false,
            req_back: false,
            req_forward: false,
            req_toggle_pick: false,
            req_close: false,
            stage_rect: None,
            file_mtime: None,
        }
    }
}

pub fn path_to_file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(raw.len() + 8);
    if !raw.starts_with('/') {
        encoded.push('/');
    }
    for (i, &b) in raw.as_bytes().iter().enumerate() {
        let is_drive_colon = b == b':' && i == 1 && raw.as_bytes()[0].is_ascii_alphabetic();
        let unreserved = b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/')
            || is_drive_colon;
        if unreserved {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    format!("file://{encoded}")
}

pub fn file_url_to_path(url: &str) -> Option<PathBuf> {
    let rest = if url.len() >= 7 && url[..7].eq_ignore_ascii_case("file://") {
        &url[7..]
    } else {
        return None;
    };
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let raw = rest.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let (Some(hi), Some(lo)) = (hex_val(raw[i + 1]), hex_val(raw[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(raw[i]);
        i += 1;
    }
    let mut decoded = String::from_utf8_lossy(&out).into_owned();
    let bytes = decoded.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        decoded.remove(0);
    }
    if decoded.is_empty() {
        None
    } else {
        Some(PathBuf::from(decoded))
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn normalize_preview_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("vbscript:")
    {
        return None;
    }
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
    {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with('/') {
        return Some(path_to_file_url(Path::new(trimmed)));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return Some(path_to_file_url(&PathBuf::from(home).join(rest)));
        }
    }
    if trimmed.starts_with(':') {
        return Some(format!("http://localhost{trimmed}"));
    }
    if lower.starts_with("localhost")
        || lower.starts_with("127.0.0.1")
        || lower.starts_with("[::1]")
    {
        return Some(format!("http://{trimmed}"));
    }
    Some(format!("https://{trimmed}"))
}

pub fn parse_bridge_message(raw: &str) -> Option<WebPreviewEvent> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let msg_type = val.get("type")?.as_str()?;
    match msg_type {
        "cancel" => Some(WebPreviewEvent::PickerCancelled),
        "url" => {
            let url = val.get("url")?.as_str()?.to_string();
            Some(WebPreviewEvent::UrlChanged(url))
        }
        "picked" => {
            let url = val
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let selector = val
                .get("selector")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let tag = val
                .get("tag")
                .and_then(|v| v.as_str())
                .unwrap_or("element")
                .to_string();
            let id = val
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let classes = val
                .get("classes")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|c| c.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .collect()
                })
                .unwrap_or_default();
            let text = val
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let rect = val.get("rect").and_then(|v| v.as_array()).and_then(|arr| {
                if arr.len() == 4 {
                    Some([
                        arr[0].as_f64()?.round() as i32,
                        arr[1].as_f64()?.round() as i32,
                        arr[2].as_f64()?.round() as i32,
                        arr[3].as_f64()?.round() as i32,
                    ])
                } else {
                    None
                }
            });
            let html = val
                .get("html")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            Some(WebPreviewEvent::Picked(PickedElement {
                url,
                selector,
                tag,
                id,
                classes,
                text,
                rect,
                html,
            }))
        }
        _ => None,
    }
}

pub fn format_picked_element_for_terminal(el: &PickedElement) -> String {
    let mut lines = vec!["[Web Element]".to_string()];
    if !el.url.is_empty() {
        lines.push(format!("URL: {}", el.url));
    }
    if !el.selector.is_empty() {
        lines.push(format!("Selector: {}", el.selector));
    }
    let mut meta = format!("Tag: <{}>", el.tag);
    if let Some([x, y, w, h]) = el.rect {
        meta.push_str(&format!(" | Rect: {w}x{h} at ({x}, {y})"));
    }
    lines.push(meta);
    if !el.text.is_empty() {
        let collapsed = el.text.split_whitespace().collect::<Vec<_>>().join(" ");
        lines.push(format!("Text: \"{}\"", truncate_chars(&collapsed, 160)));
    }
    if !el.html.is_empty() {
        let compact = el.html.split_whitespace().collect::<Vec<_>>().join(" ");
        lines.push(format!("HTML: {}", truncate_chars(&compact, 280)));
    }
    let mut out = lines.join("\n");
    out.push(' ');
    out
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

pub fn egui_rect_to_macos_rect(
    rect: egui::Rect,
    content_height: f64,
    is_flipped: bool,
) -> (f64, f64, f64, f64) {
    let x = rect.min.x as f64;
    let w = rect.width().max(1.0) as f64;
    let h = rect.height().max(1.0) as f64;
    let y = if is_flipped {
        rect.min.y as f64
    } else {
        (content_height - rect.max.y as f64).max(0.0)
    };
    (x, y, w, h)
}

#[cfg(target_os = "macos")]
const PICKER_JS: &str = r#"(() => {
  if (window.__repodeckPicker) return;
  let active = false;
  let overlay = null;
  let label = null;
  let lastEl = null;

  function ensureOverlay() {
    if (!overlay) {
      overlay = document.createElement('div');
      overlay.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483646;border:2px solid #2ed8f3;background:rgba(46,216,243,0.14);border-radius:3px;box-sizing:border-box;';
      document.documentElement.appendChild(overlay);
    }
    if (!label) {
      label = document.createElement('div');
      label.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;background:#0f131c;color:#e6f6fb;border:1px solid #2ed8f3;border-radius:4px;padding:2px 6px;font:11px/1.3 monospace;max-width:420px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;';
      document.documentElement.appendChild(label);
    }
  }

  function removeOverlay() {
    if (overlay && overlay.parentNode) overlay.parentNode.removeChild(overlay);
    if (label && label.parentNode) label.parentNode.removeChild(label);
    overlay = null;
    label = null;
    lastEl = null;
  }

  function cssEscapeIdent(s) {
    return (window.CSS && CSS.escape) ? CSS.escape(s) : String(s).replace(/([^\w-])/g, '\\$1');
  }

  function buildSelector(el) {
    if (!el || el.nodeType !== 1) return '';
    if (el.id) return '#' + cssEscapeIdent(el.id);
    const parts = [];
    let cur = el;
    let depth = 0;
    while (cur && cur.nodeType === 1 && depth < 5) {
      let part = cur.tagName.toLowerCase();
      if (cur.id) {
        parts.unshift('#' + cssEscapeIdent(cur.id));
        break;
      }
      const cls = Array.from(cur.classList || []).slice(0, 2);
      if (cls.length) {
        part += '.' + cls.map(cssEscapeIdent).join('.');
      } else if (cur.parentElement) {
        const siblings = Array.from(cur.parentElement.children).filter(c => c.tagName === cur.tagName);
        if (siblings.length > 1) {
          part += ':nth-of-type(' + (siblings.indexOf(cur) + 1) + ')';
        }
      }
      parts.unshift(part);
      cur = cur.parentElement;
      depth++;
    }
    return parts.join(' > ');
  }

  function post(payload) {
    try {
      if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.repodeck) {
        window.webkit.messageHandlers.repodeck.postMessage(JSON.stringify(payload));
      }
    } catch (_) {}
  }

  function onMove(e) {
    if (!active) return;
    const el = document.elementFromPoint(e.clientX, e.clientY);
    if (!el || el === overlay || el === label || el === lastEl) return;
    lastEl = el;
    ensureOverlay();
    const r = el.getBoundingClientRect();
    overlay.style.left = r.left + 'px';
    overlay.style.top = r.top + 'px';
    overlay.style.width = r.width + 'px';
    overlay.style.height = r.height + 'px';
    const sel = buildSelector(el);
    label.textContent = sel;
    label.style.left = Math.max(4, Math.min(r.left, window.innerWidth - 220)) + 'px';
    label.style.top = (r.top > 24 ? r.top - 22 : r.bottom + 4) + 'px';
  }

  function onClick(e) {
    if (!active) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    const el = document.elementFromPoint(e.clientX, e.clientY) || e.target;
    stop();
    if (!el || el.nodeType !== 1) {
      post({ type: 'cancel' });
      return;
    }
    const r = el.getBoundingClientRect();
    const rawHtml = (el.outerHTML || '').slice(0, 400);
    const text = (el.innerText || el.textContent || '').trim().slice(0, 220);
    post({
      type: 'picked',
      url: location.href,
      selector: buildSelector(el),
      tag: el.tagName.toLowerCase(),
      id: el.id || '',
      classes: Array.from(el.classList || []).slice(0, 8),
      text: text,
      rect: [r.left, r.top, r.width, r.height],
      html: rawHtml
    });
  }

  function onKey(e) {
    if (!active) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopImmediatePropagation();
      stop();
      post({ type: 'cancel' });
    }
  }

  function start() {
    if (active) return;
    active = true;
    ensureOverlay();
    document.addEventListener('mousemove', onMove, true);
    document.addEventListener('click', onClick, true);
    document.addEventListener('keydown', onKey, true);
  }

  function stop() {
    if (!active) return;
    active = false;
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('click', onClick, true);
    document.removeEventListener('keydown', onKey, true);
    removeOverlay();
  }

  window.__repodeckPicker = { start, stop };
})();"#;

#[cfg(target_os = "macos")]
mod platform {
    use super::{
        egui_rect_to_macos_rect, file_url_to_path, parse_bridge_message, WebPreviewEvent,
        PICKER_JS,
    };
    use std::path::Path;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, define_class, msg_send, AnyThread, ClassType, DefinedClass};
    use objc2_app_kit::{NSApplication, NSView};
    use objc2_foundation::{
        MainThreadMarker, NSObject, NSPoint, NSRect, NSSize, NSString, NSURLRequest, NSURL,
    };
    use std::sync::mpsc;

    #[link(name = "WebKit", kind = "framework")]
    extern "C" {}

    struct BridgeIvars {
        tx: mpsc::Sender<String>,
        ctx: egui::Context,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements and BridgeHandler has no custom Drop.
        #[unsafe(super(NSObject))]
        #[ivars = BridgeIvars]
        struct BridgeHandler;

        impl BridgeHandler {
            #[unsafe(method(userContentController:didReceiveScriptMessage:))]
            fn did_receive_script_message(&self, _controller: &AnyObject, message: &AnyObject) {
                unsafe {
                    let body: Option<Retained<AnyObject>> = msg_send![message, body];
                    let Some(body) = body else {
                        return;
                    };
                    let is_str: bool = msg_send![&*body, isKindOfClass: NSString::class()];
                    if is_str {
                        let s = (&*(&*body as *const AnyObject as *const NSString)).to_string();
                        let _ = self.ivars().tx.send(s);
                        self.ivars().ctx.request_repaint();
                    }
                }
            }
        }
    );

    impl BridgeHandler {
        fn new(tx: mpsc::Sender<String>, ctx: egui::Context) -> Retained<Self> {
            let this = Self::alloc().set_ivars(BridgeIvars { tx, ctx });
            unsafe { msg_send![super(this), init] }
        }
    }

    pub struct NativeWebView {
        webview: Retained<NSObject>,
        ucc: Retained<NSObject>,
        content_view: Retained<NSView>,
        rx: mpsc::Receiver<String>,
        last_frame: Option<(f64, f64, f64, f64)>,
        is_hidden: bool,
    }

    impl NativeWebView {
        pub fn new(ctx: egui::Context) -> Result<Self, String> {
            let mtm = MainThreadMarker::new()
                .ok_or_else(|| "WKWebView must be created on the main thread".to_string())?;
            let app = NSApplication::sharedApplication(mtm);
            let window = app
                .mainWindow()
                .or_else(|| app.keyWindow())
                .or_else(|| app.windows().firstObject())
                .ok_or_else(|| "Could not find host application window".to_string())?;
            let content_view = window
                .contentView()
                .ok_or_else(|| "Host window has no contentView".to_string())?;

            let (tx, rx) = mpsc::channel();
            let handler = BridgeHandler::new(tx, ctx);
            let handler_name = NSString::from_str("repodeck");

            unsafe {
                let config: Retained<NSObject> =
                    msg_send![class!(WKWebViewConfiguration), new];
                let ucc: Retained<NSObject> = msg_send![&*config, userContentController];
                let _: () = msg_send![
                    &*ucc,
                    addScriptMessageHandler: &*handler,
                    name: &*handler_name
                ];
                let init_frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
                let alloc = msg_send![class!(WKWebView), alloc];
                let webview: Retained<NSObject> = msg_send![
                    alloc,
                    initWithFrame: init_frame,
                    configuration: &*config
                ];
                let wv_view = &*(&*webview as *const NSObject as *const NSView);
                wv_view.setHidden(true);
                content_view.addSubview(wv_view);

                Ok(Self {
                    webview,
                    ucc,
                    content_view,
                    rx,
                    last_frame: None,
                    is_hidden: true,
                })
            }
        }

        pub fn navigate(&self, url_str: &str, read_root: Option<&Path>) -> Result<(), String> {
            if let Some(local_path) = file_url_to_path(url_str) {
                let ns_file = NSString::from_str(&local_path.to_string_lossy());
                let file_url = NSURL::fileURLWithPath(&ns_file);
                let access_dir = match read_root {
                    Some(root) if local_path.starts_with(root) => root,
                    _ => local_path.parent().unwrap_or(&local_path),
                };
                let ns_access = NSString::from_str(&access_dir.to_string_lossy());
                let access_url = NSURL::fileURLWithPath_isDirectory(&ns_access, true);
                unsafe {
                    let _: Option<Retained<AnyObject>> = msg_send![
                        &*self.webview,
                        loadFileURL: &*file_url,
                        allowingReadAccessToURL: &*access_url
                    ];
                }
                return Ok(());
            }
            let ns_url_str = NSString::from_str(url_str);
            let url = NSURL::URLWithString(&ns_url_str)
                .ok_or_else(|| format!("Invalid URL: {url_str}"))?;
            let req = NSURLRequest::requestWithURL(&url);
            unsafe {
                let _: Retained<AnyObject> = msg_send![&*self.webview, loadRequest: &*req];
            }
            Ok(())
        }

        pub fn reload(&self) {
            unsafe {
                let _: Option<Retained<AnyObject>> = msg_send![&*self.webview, reload];
            }
        }

        pub fn go_back(&self) {
            unsafe {
                let _: Option<Retained<AnyObject>> = msg_send![&*self.webview, goBack];
            }
        }

        pub fn go_forward(&self) {
            unsafe {
                let _: Option<Retained<AnyObject>> = msg_send![&*self.webview, goForward];
            }
        }

        pub fn current_url(&self) -> Option<String> {
            unsafe {
                let url: Option<Retained<NSURL>> = msg_send![&*self.webview, URL];
                url.and_then(|u| u.absoluteString().map(|s| s.to_string()))
            }
        }

        pub fn set_picker_active(&self, active: bool) {
            let script = if active {
                format!("{PICKER_JS}\nwindow.__repodeckPicker.start();")
            } else {
                "if (window.__repodeckPicker) window.__repodeckPicker.stop();".to_string()
            };
            let ns_script = NSString::from_str(&script);
            unsafe {
                let _: () = msg_send![
                    &*self.webview,
                    evaluateJavaScript: &*ns_script,
                    completionHandler: std::ptr::null::<AnyObject>()
                ];
            }
        }

        pub fn sync_frame(&mut self, rect: Option<egui::Rect>) {
            let wv_view = unsafe { &*(&*self.webview as *const NSObject as *const NSView) };
            let Some(rect) = rect else {
                if !self.is_hidden {
                    wv_view.setHidden(true);
                    self.is_hidden = true;
                }
                return;
            };
            let content_h = self.content_view.frame().size.height;
            let flipped = self.content_view.isFlipped();
            let frame = egui_rect_to_macos_rect(rect, content_h, flipped);
            let moved = self.last_frame.is_none_or(|prev| {
                (prev.0 - frame.0).abs() > 0.5
                    || (prev.1 - frame.1).abs() > 0.5
                    || (prev.2 - frame.2).abs() > 0.5
                    || (prev.3 - frame.3).abs() > 0.5
            });
            if moved {
                wv_view.setFrame(NSRect::new(
                    NSPoint::new(frame.0, frame.1),
                    NSSize::new(frame.2, frame.3),
                ));
                self.last_frame = Some(frame);
            }
            if self.is_hidden {
                wv_view.setHidden(false);
                self.is_hidden = false;
            }
        }

        pub fn poll_events(&self) -> Vec<WebPreviewEvent> {
            let mut events = Vec::new();
            while let Ok(raw) = self.rx.try_recv() {
                if let Some(ev) = parse_bridge_message(&raw) {
                    events.push(ev);
                }
            }
            events
        }
    }

    impl Drop for NativeWebView {
        fn drop(&mut self) {
            let handler_name = NSString::from_str("repodeck");
            unsafe {
                let _: () = msg_send![&*self.ucc, removeScriptMessageHandlerForName: &*handler_name];
                let wv_view = &*(&*self.webview as *const NSObject as *const NSView);
                wv_view.removeFromSuperview();
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::WebPreviewEvent;

    pub struct NativeWebView;

    impl NativeWebView {
        pub fn new(_ctx: egui::Context) -> Result<Self, String> {
            Err("In-app WebView preview is currently available on macOS; use Open External to view in your browser.".to_string())
        }

        pub fn navigate(&self, _url: &str, _read_root: Option<&std::path::Path>) -> Result<(), String> {
            Ok(())
        }

        pub fn reload(&self) {}
        pub fn go_back(&self) {}
        pub fn go_forward(&self) {}
        pub fn current_url(&self) -> Option<String> {
            None
        }
        pub fn set_picker_active(&self, _active: bool) {}
        pub fn sync_frame(&mut self, _rect: Option<egui::Rect>) {}
        pub fn poll_events(&self) -> Vec<WebPreviewEvent> {
            Vec::new()
        }
    }
}

pub use platform::NativeWebView;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_dev_urls_and_rejects_unsafe_schemes() {
        assert_eq!(normalize_preview_url("  "), None);
        assert_eq!(normalize_preview_url("javascript:alert(1)"), None);
        assert_eq!(normalize_preview_url("data:text/html,hi"), None);
        assert_eq!(
            normalize_preview_url(":5173"),
            Some("http://localhost:5173".into())
        );
        assert_eq!(
            normalize_preview_url("localhost:3000/app"),
            Some("http://localhost:3000/app".into())
        );
        assert_eq!(
            normalize_preview_url("127.0.0.1:8080"),
            Some("http://127.0.0.1:8080".into())
        );
        assert_eq!(
            normalize_preview_url("example.com"),
            Some("https://example.com".into())
        );
        assert_eq!(
            normalize_preview_url("https://example.com/docs"),
            Some("https://example.com/docs".into())
        );
        assert_eq!(
            normalize_preview_url("/tmp/my page/index.html"),
            Some("file:///tmp/my%20page/index.html".into())
        );
    }

    #[test]
    fn file_url_round_trips_spaces_and_thai_paths() {
        let path = PathBuf::from("/tmp/my project/หน้าเว็บ.html");
        let url = path_to_file_url(&path);
        assert!(url.starts_with("file:///tmp/my%20project/"));
        assert!(url.ends_with(".html"));
        assert_eq!(file_url_to_path(&url), Some(path));
        assert_eq!(
            file_url_to_path("file:///tmp/demo/index.html?v=1#top"),
            Some(PathBuf::from("/tmp/demo/index.html"))
        );
        assert_eq!(file_url_to_path("http://localhost:3000"), None);
    }

    #[test]
    fn parses_bridge_messages_and_formats_picked_element_for_terminal() {
        assert_eq!(
            parse_bridge_message(r#"{"type":"cancel"}"#),
            Some(WebPreviewEvent::PickerCancelled)
        );
        let raw = r#"{"type":"picked","url":"http://localhost:3000","selector":"button.cta","tag":"button","id":"","classes":["cta","primary"],"text":"Save   changes","rect":[12.4,48.8,120.2,36.1],"html":"<button class=\"cta\">Save changes</button>"}"#;
        let Some(WebPreviewEvent::Picked(el)) = parse_bridge_message(raw) else {
            panic!("expected Picked event");
        };
        assert_eq!(el.selector, "button.cta");
        assert_eq!(el.rect, Some([12, 49, 120, 36]));
        let formatted = format_picked_element_for_terminal(&el);
        assert!(formatted.contains("URL: http://localhost:3000"));
        assert!(formatted.contains("Selector: button.cta"));
        assert!(formatted.contains("Tag: <button> | Rect: 120x36 at (12, 49)"));
        assert!(formatted.contains("Text: \"Save changes\""));
        assert!(formatted.ends_with(' '));
    }

    #[test]
    fn computes_nsview_frame_for_flipped_and_unflipped_coords() {
        let rect = egui::Rect::from_min_max(egui::pos2(300.0, 100.0), egui::pos2(900.0, 500.0));
        assert_eq!(
            egui_rect_to_macos_rect(rect, 800.0, false),
            (300.0, 300.0, 600.0, 400.0)
        );
        assert_eq!(
            egui_rect_to_macos_rect(rect, 800.0, true),
            (300.0, 100.0, 600.0, 400.0)
        );
    }
}
