use crate::viewmodel::{AppEvent, AppViewModel, IpcCmd, UiEffect};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::http::{Response, header::CONTENT_TYPE};
use wry::{WebView, WebViewBuilder};

const INDEX_HTML: &[u8] = include_bytes!("../assets/index.html");
const STYLES_CSS: &[u8] = include_bytes!("../assets/styles.css");
const I18N_JSON: &[u8] = include_bytes!("../assets/i18n.json");
const I18N_JS: &[u8] = include_bytes!("../assets/i18n.js");
const APP_JS: &[u8] = include_bytes!("../assets/app.js");
const BG_LINDEN_PNG: &[u8] = include_bytes!("../assets/bg_linden.png");
const APP_LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");

fn push_state(webview: &WebView, vm: &AppViewModel) {
    if let Ok(json) = serde_json::to_string(&vm.build_dto()) {
        let script = format!("window.__onState && window.__onState({json});");
        let _ = webview.evaluate_script(&script);
    }
}

fn push_toast(webview: &WebView, msg: &str) {
    if let Ok(json_msg) = serde_json::to_string(msg) {
        let script = format!("window.__onToast && window.__onToast({json_msg});");
        let _ = webview.evaluate_script(&script);
    }
}

fn push_progress(webview: &WebView, mode: &str) {
    if let Ok(json_mode) = serde_json::to_string(mode) {
        let script = format!("window.__onProgress && window.__onProgress({json_mode});");
        let _ = webview.evaluate_script(&script);
    }
}

fn apply_effects(
    effects: Vec<UiEffect>,
    webview: &WebView,
    window: &tao::window::Window,
    vm: &AppViewModel,
    control_flow: &mut ControlFlow,
) {
    for effect in effects {
        match effect {
            UiEffect::PushState => push_state(webview, vm),
            UiEffect::Toast(msg) => push_toast(webview, &msg),
            UiEffect::Progress(mode) => push_progress(webview, mode),
            UiEffect::MinimizeWindow => window.set_minimized(true),
            UiEffect::DragWindow => {
                let _ = window.drag_window();
            }
            UiEffect::Exit => *control_flow = ControlFlow::Exit,
        }
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("Muscle Memory")
        .with_inner_size(LogicalSize::new(900.0, 560.0))
        .with_resizable(false)
        .with_decorations(false)
        .with_window_icon(load_window_icon())
        .build(&event_loop)?;

    apply_win11_rounded_corners(&window);

    let ipc_proxy = proxy.clone();
    let webview = WebViewBuilder::new()
        .with_custom_protocol("musclememory".into(), |_id, request| {
            let path = request.uri().path();
            let (body, mime) = if path.ends_with("styles.css") {
                (STYLES_CSS.to_vec(), "text/css; charset=utf-8")
            } else if path.ends_with("i18n.js") {
                let mut combined = Vec::with_capacity(I18N_JSON.len() + I18N_JS.len() + 32);
                combined.extend_from_slice(b"const I18N_DICT = ");
                combined.extend_from_slice(I18N_JSON);
                combined.extend_from_slice(b";\n");
                combined.extend_from_slice(I18N_JS);
                (combined, "application/javascript; charset=utf-8")
            } else if path.ends_with("app.js") {
                (APP_JS.to_vec(), "application/javascript; charset=utf-8")
            } else if path.ends_with("bg_linden.png") {
                (BG_LINDEN_PNG.to_vec(), "image/png")
            } else {
                (INDEX_HTML.to_vec(), "text/html; charset=utf-8")
            };
            Response::builder()
                .header(CONTENT_TYPE, mime)
                .body(body.into())
                .unwrap()
        })
        .with_url("musclememory://localhost/index.html")
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(AppEvent::Ipc(req.body().to_string()));
        })
        .build(&window)?;

    let mut vm = AppViewModel::new(proxy);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                vm.cancel_polling();
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(AppEvent::Ipc(raw)) => {
                let Ok(cmd) = serde_json::from_str::<IpcCmd>(&raw) else {
                    return;
                };
                let fx = vm.handle_cmd(cmd);
                apply_effects(fx, &webview, &window, &vm, control_flow);
            }
            Event::UserEvent(AppEvent::Bg(msg)) => {
                let fx = vm.handle_bg(msg);
                apply_effects(fx, &webview, &window, &vm, control_flow);
            }
            _ => {}
        }
    });
}

fn load_window_icon() -> Option<tao::window::Icon> {
    let img = image::load_from_memory(APP_LOGO_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    tao::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn apply_win11_rounded_corners(window: &tao::window::Window) {
    use tao::platform::windows::WindowExtWindows;
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const std::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    let hwnd = window.hwnd();
    let pref = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}
