mod dns_proxy;
mod external_surface;
mod keyutils;

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use demo_support::{DemoStatus, RenderPath};
use dns_proxy::DnsProxy;
use euclid::Scale;
use external_surface::external_surface;
use grafting::servo::{
    CapturingRenderingContext, ServoWgpuInteropAdapter, ServoWgpuRenderingContext,
};
use masonry::theme::default_property_set;
use masonry_winit::app::{AppDriver, MasonryState, MasonryUserEvent};
use rustls::crypto::aws_lc_rs;
use servo::{
    DevicePoint, EventLoopWaker, InputEvent, MouseButton as ServoMouseButton, MouseButtonAction,
    MouseButtonEvent, MouseLeftViewportEvent, MouseMoveEvent, Preferences, RenderingContext, Servo,
    ServoBuilder, WebView, WebViewBuilder, WebViewDelegate, WheelDelta, WheelEvent, WheelMode,
};
use tokio::sync::watch;
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::error::EventLoopError;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::ModifiersState;
use xilem::core::fork;
use xilem::view::{FlexExt, flex_col, flex_row, label, task_raw, text_button, text_input};
use xilem::{EventLoop, WidgetView, WindowOptions, Xilem};

struct AppState {
    nav_input: String,
    status: String,
    search_engine: SearchEngine,
    tabs: Vec<String>,
    active_tab: usize,
    settings_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SearchEngine {
    Brave,
    Ecosia,
}

impl SearchEngine {
    const ALL: [Self; 2] = [Self::Brave, Self::Ecosia];

    fn name(self) -> &'static str {
        match self {
            Self::Brave => "Brave Search",
            Self::Ecosia => "Ecosia",
        }
    }

    fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|engine| *engine == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    fn search_url(self, query: &str) -> Result<Url, url::ParseError> {
        let base = match self {
            Self::Brave => "https://search.brave.com/search",
            Self::Ecosia => "https://www.ecosia.org/search",
        };
        let mut url = Url::parse(base)?;
        url.query_pairs_mut().append_pair("q", query);
        Ok(url)
    }
}

#[derive(Clone)]
enum NavigationRequest {
    Navigate(String, SearchEngine),
    Back,
    Forward,
    Reload,
    NewTab,
    SelectTab(usize),
    CloseTab(usize),
}

fn app_logic(
    state: &mut AppState,
    status_rx: watch::Receiver<String>,
    nav_request: Arc<Mutex<Option<NavigationRequest>>>,
) -> impl WidgetView<AppState> + use<> {
    let nav_for_enter = nav_request.clone();
    let nav_for_go = nav_request.clone();
    let nav_for_back = nav_request.clone();
    let nav_for_forward = nav_request.clone();
    let nav_for_reload = nav_request.clone();
    let nav_for_new_tab = nav_request.clone();
    let nav_for_select_tab = nav_request.clone();
    let nav_for_close_tab = nav_request.clone();
    let nav_bar = flex_row((
        text_input(
            state.nav_input.clone(),
            |state: &mut AppState, new_text: String| {
                state.nav_input = new_text;
            },
        )
        .on_enter(move |state: &mut AppState, _text: String| {
            *nav_for_enter.lock().unwrap() = Some(NavigationRequest::Navigate(
                state.nav_input.clone(),
                state.search_engine,
            ));
        })
        .flex(1.0),
        text_button("Go", move |state: &mut AppState| {
            *nav_for_go.lock().unwrap() = Some(NavigationRequest::Navigate(
                state.nav_input.clone(),
                state.search_engine,
            ));
        }),
        text_button(
            "Search: ".to_owned() + state.search_engine.name(),
            |state: &mut AppState| {
                state.search_engine = state.search_engine.next();
            },
        ),
        text_button("Back", move |_state: &mut AppState| {
            *nav_for_back.lock().unwrap() = Some(NavigationRequest::Back);
        }),
        text_button("Forward", move |_state: &mut AppState| {
            *nav_for_forward.lock().unwrap() = Some(NavigationRequest::Forward);
        }),
        text_button("Reload", move |_state: &mut AppState| {
            *nav_for_reload.lock().unwrap() = Some(NavigationRequest::Reload);
        }),
        text_button("Settings", |state: &mut AppState| {
            state.settings_open = !state.settings_open;
        }),
    ));

    let tabs_bar = flex_row(
        state
            .tabs
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let select = nav_for_select_tab.clone();
                let close = nav_for_close_tab.clone();
                let title = if index == state.active_tab {
                    format!("● {name}")
                } else {
                    name.clone()
                };
                flex_row((
                    text_button(title, move |state: &mut AppState| {
                        state.active_tab = index;
                        *select.lock().unwrap() = Some(NavigationRequest::SelectTab(index));
                    }),
                    text_button("×", move |state: &mut AppState| {
                        if state.tabs.len() > 1 && index < state.tabs.len() {
                            state.tabs.remove(index);
                            if state.active_tab >= state.tabs.len() {
                                state.active_tab = state.tabs.len() - 1;
                            } else if state.active_tab > index {
                                state.active_tab -= 1;
                            }
                            *close.lock().unwrap() = Some(NavigationRequest::CloseTab(index));
                        }
                    }),
                ))
            })
            .collect::<Vec<_>>(),
    );
    let new_tab = text_button("+", move |state: &mut AppState| {
        state.tabs.push(format!("Tab {}", state.tabs.len() + 1));
        state.active_tab = state.tabs.len() - 1;
        *nav_for_new_tab.lock().unwrap() = Some(NavigationRequest::NewTab);
    });

    let settings_panel = if state.settings_open {
        Some(flex_col((
            label("Aurum Settings"),
            label("General"),
            label("Startup page: about:blank"),
            label("Search"),
            text_button(
                format!("Default search engine: {}", state.search_engine.name()),
                |state: &mut AppState| state.search_engine = state.search_engine.next(),
            ),
            label("Privacy & Security"),
            label("Encrypted DNS: Quad9 DNS-over-QUIC with DNS-over-HTTP/3 fallback"),
            label("Browser telemetry: disabled by default"),
            label("Appearance"),
            label("Native dark interface"),
            text_button("Close settings", |state: &mut AppState| {
                state.settings_open = false;
            }),
        )))
    } else {
        None
    };

    fork(
        flex_col((
            nav_bar,
            flex_row((tabs_bar, new_tab)),
            settings_panel,
            label(state.status.clone()),
            external_surface().flex(1.0),
        )),
        task_raw(
            move |proxy, _shutdown| {
                let mut rx = status_rx.clone();
                async move {
                    while rx.changed().await.is_ok() {
                        let status = rx.borrow_and_update().clone();
                        if proxy.message(status).is_err() {
                            break;
                        }
                    }
                }
            },
            |state: &mut AppState, status: String| {
                state.status = status;
            },
        ),
    )
}

enum Pipeline {
    Gpu(ServoWgpuInteropAdapter),
    Cpu(Rc<CapturingRenderingContext>),
}

struct ServoState {
    servo: Servo,
    webviews: Vec<WebView>,
    active_tab: usize,
    rendering_context: Rc<dyn RenderingContext>,
    scale_factor: f32,
    pipeline: Pipeline,
    device: wgpu::Device,
    queue: wgpu::Queue,
    viewport: PhysicalSize<u32>,
    status: DemoStatus,
    last_pixel_state: Option<bool>,
}

impl ServoState {
    fn init(
        device: wgpu::Device,
        queue: wgpu::Queue,
        viewport: PhysicalSize<u32>,
        scale_factor: f64,
        initial_url: Url,
        event_loop_waker: Box<dyn EventLoopWaker>,
        dns_proxy_uri: Option<String>,
    ) -> Result<Self, String> {
        let force_cpu = std::env::var_os("AURUM_FORCE_CPU_READBACK").is_some();
        let gpu_result = if force_cpu {
            eprintln!("[aurum/render] CPU readback forced by AURUM_FORCE_CPU_READBACK");
            None
        } else {
            Some(ServoWgpuInteropAdapter::new(
                device.clone(),
                queue.clone(),
                viewport,
            ))
        };

        let (pipeline, context, status) = match gpu_result {
            Some(Ok(interop)) => {
                eprintln!("[aurum/render] GPU import pipeline initialised");
                let context = interop.rendering_context();
                let status = DemoStatus::new(RenderPath::GpuImport);
                (Pipeline::Gpu(interop), context, status)
            }
            gpu => {
                if let Some(Err(err)) = gpu {
                    eprintln!("[aurum/render] GPU import unavailable, using CPU readback: {err:?}");
                }
                let render_ctx = Rc::new(
                    ServoWgpuRenderingContext::new(viewport)
                        .map_err(|e| format!("surfman error: {e:?}"))?,
                );
                let capture = Rc::new(CapturingRenderingContext::new(render_ctx));
                let context: Rc<dyn RenderingContext> = capture.clone();
                (
                    Pipeline::Cpu(capture),
                    context,
                    DemoStatus::new(RenderPath::CpuReadback),
                )
            }
        };

        let mut preferences = Preferences::default();
        if let Some(proxy_uri) = dns_proxy_uri {
            preferences.network_http_proxy_uri = proxy_uri.clone();
            preferences.network_https_proxy_uri = proxy_uri;
            preferences.network_http_no_proxy = "localhost,127.0.0.1,::1".to_owned();
            eprintln!("[aurum/dns] Servo HTTP and HTTPS traffic routed through Quad9 proxy");
        }
        let servo = ServoBuilder::default()
            .preferences(preferences)
            .event_loop_waker(event_loop_waker)
            .build();
        servo.setup_logging();

        let webview = WebViewBuilder::new(&servo, context.clone())
            .url(initial_url)
            .hidpi_scale_factor(Scale::new(scale_factor as f32))
            .delegate(Rc::new(DemoDelegate))
            .build();

        Ok(Self {
            servo,
            webviews: vec![webview],
            active_tab: 0,
            rendering_context: context,
            scale_factor: scale_factor as f32,
            pipeline,
            device,
            queue,
            viewport,
            status,
            last_pixel_state: None,
        })
    }

    fn active_webview(&self) -> &WebView {
        &self.webviews[self.active_tab]
    }

    fn new_tab(&mut self) {
        let url = Url::parse("about:blank").expect("about:blank is a valid URL");
        let webview = WebViewBuilder::new(&self.servo, self.rendering_context.clone())
            .url(url)
            .hidpi_scale_factor(Scale::new(self.scale_factor))
            .delegate(Rc::new(DemoDelegate))
            .build();
        self.active_webview().hide();
        self.webviews.push(webview);
        self.active_tab = self.webviews.len() - 1;
        self.active_webview().show();
        self.active_webview().set_focused(true);
    }

    fn select_tab(&mut self, index: usize) {
        if index >= self.webviews.len() || index == self.active_tab {
            return;
        }
        self.active_webview().set_focused(false);
        self.active_webview().hide();
        self.active_tab = index;
        self.active_webview().show();
        self.active_webview().set_focused(true);
    }

    fn close_tab(&mut self, index: usize) {
        if self.webviews.len() <= 1 || index >= self.webviews.len() {
            return;
        }
        let was_active = index == self.active_tab;
        self.webviews.remove(index);
        if index < self.active_tab {
            self.active_tab -= 1;
        } else if was_active && self.active_tab >= self.webviews.len() {
            self.active_tab = self.webviews.len() - 1;
        }
        self.active_webview().show();
        self.active_webview().set_focused(true);
    }

    fn take_frame(&mut self) -> Option<wgpu::Texture> {
        match &self.pipeline {
            Pipeline::Gpu(interop) => {
                interop.rendering_context().present();
                let imported = interop.take_imported_texture()?;
                self.status.set_frame(
                    RenderPath::GpuImport,
                    imported.size.width,
                    imported.size.height,
                );
                Some(imported.texture)
            }
            Pipeline::Cpu(capture) => {
                capture.present();
                let rgba = capture.take_frame()?;
                let (width, height) = rgba.dimensions();
                if std::env::var_os("AURUM_FRAME_TRACE").is_some() {
                    let pixels = rgba.as_raw();
                    let non_black_pixels = pixels
                        .chunks_exact(4)
                        .filter(|pixel| pixel[0] > 8 || pixel[1] > 8 || pixel[2] > 8)
                        .count();
                    let has_content = non_black_pixels > 0;
                    if self.last_pixel_state != Some(has_content) {
                        let checksum = pixels.iter().fold(0xcbf29ce484222325_u64, |hash, byte| {
                            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
                        });
                        eprintln!(
                            "[aurum/render] CPU frame pixels: non_black={non_black_pixels}/{} checksum={checksum:016x}",
                            width as u64 * height as u64
                        );
                    }
                    self.last_pixel_state = Some(has_content);
                }
                self.status
                    .set_frame(RenderPath::CpuReadback, width, height);
                let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("servo readback"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_DST
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                self.queue.write_texture(
                    texture.as_image_copy(),
                    rgba.as_raw(),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                    texture.size(),
                );
                Some(texture)
            }
        }
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size != self.viewport {
            self.viewport = size;
            if let Pipeline::Cpu(capture) = &self.pipeline {
                capture.resize(size);
            }
            for webview in &self.webviews {
                webview.resize(size);
            }
        }
    }
}

#[derive(Clone)]
struct ProxyWaker(EventLoopProxy<MasonryUserEvent>);

impl EventLoopWaker for ProxyWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        let _ = self.0.send_event(MasonryUserEvent::WakeUp);
    }
}

struct DemoDelegate;

impl WebViewDelegate for DemoDelegate {
    fn notify_url_changed(&self, _webview: WebView, url: Url) {
        eprintln!("[aurum/servo] URL changed: {url}");
    }

    fn notify_closed(&self, _webview: WebView) {
        eprintln!("[aurum/servo] WebView closed by page (window.close)");
    }

    fn notify_crashed(&self, _webview: WebView, reason: String, backtrace: Option<String>) {
        eprintln!("[aurum/servo] CRASH: {reason}");
        if let Some(bt) = backtrace {
            eprintln!("{bt}");
        }
    }
}

struct ServoXilemApp {
    masonry_state: MasonryState,
    app_driver: Box<dyn AppDriver>,
    servo_state: Option<ServoState>,
    status_tx: watch::Sender<String>,
    nav_request: Arc<Mutex<Option<NavigationRequest>>>,
    initial_url: Url,
    servo_waker: ProxyWaker,
    servo_failed: bool,
    dns_proxy_uri: Option<String>,
    _dns_proxy: Option<DnsProxy>,

    cursor_position: PhysicalPosition<f64>,
    modifiers: ModifiersState,
    cursor_in_viewport: bool,
    web_content_focused: bool,
}

impl ServoXilemApp {
    fn viewport_point(&self) -> Option<DevicePoint> {
        let [x, y, width, height] = self.masonry_state.external_rect()?;
        let px = self.cursor_position.x - f64::from(x);
        let py = self.cursor_position.y - f64::from(y);
        (px >= 0.0 && py >= 0.0 && px < f64::from(width) && py < f64::from(height))
            .then(|| DevicePoint::new(px as f32, py as f32))
    }

    fn ensure_servo(&mut self) {
        if self.servo_state.is_some() || self.servo_failed {
            return;
        }
        let (Some((device, queue)), Some([_, _, width, height])) = (
            self.masonry_state.wgpu_device(),
            self.masonry_state.external_rect(),
        ) else {
            return;
        };
        let scale_factor = self.masonry_state.scale_factor().unwrap_or(1.0);
        match ServoState::init(
            device,
            queue,
            PhysicalSize::new(width, height),
            scale_factor,
            self.initial_url.clone(),
            Box::new(self.servo_waker.clone()),
            self.dns_proxy_uri.clone(),
        ) {
            Ok(state) => self.servo_state = Some(state),
            Err(err) => {
                eprintln!("Servo init failed: {err}");
                self.servo_failed = true;
            }
        }
    }
}

impl ApplicationHandler<MasonryUserEvent> for ServoXilemApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.masonry_state
            .handle_resumed(event_loop, &mut *self.app_driver);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.masonry_state.handle_suspended(event_loop);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        if let WindowEvent::ModifiersChanged(mods) = &event {
            self.modifiers = mods.state();
        }

        if let Some(ss) = &self.servo_state {
            match &event {
                WindowEvent::CursorMoved { position, .. } => {
                    self.cursor_position = *position;
                    let was_in = self.cursor_in_viewport;
                    let point = self.viewport_point();
                    self.cursor_in_viewport = point.is_some();

                    if let Some(pt) = point {
                        ss.active_webview()
                            .notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
                                pt.into(),
                            )));
                    } else if was_in {
                        ss.active_webview()
                            .notify_input_event(InputEvent::MouseLeftViewport(
                                MouseLeftViewportEvent::default(),
                            ));
                    }
                }
                WindowEvent::CursorLeft { .. } => {
                    if self.cursor_in_viewport {
                        ss.active_webview()
                            .notify_input_event(InputEvent::MouseLeftViewport(
                                MouseLeftViewportEvent::default(),
                            ));
                        self.cursor_in_viewport = false;
                    }
                }

                WindowEvent::Focused(false) => {
                    self.web_content_focused = false;
                    if self.cursor_in_viewport {
                        ss.active_webview()
                            .notify_input_event(InputEvent::MouseLeftViewport(
                                MouseLeftViewportEvent::default(),
                            ));
                        self.cursor_in_viewport = false;
                    }
                }

                WindowEvent::MouseInput { state, button, .. } => {
                    let point = self.viewport_point();
                    self.web_content_focused = point.is_some();
                    if let Some(pt) = point {
                        let action = match state {
                            ElementState::Pressed => MouseButtonAction::Down,
                            ElementState::Released => MouseButtonAction::Up,
                        };
                        let btn = match button {
                            winit::event::MouseButton::Left => ServoMouseButton::Primary,
                            winit::event::MouseButton::Right => ServoMouseButton::Secondary,
                            winit::event::MouseButton::Middle => ServoMouseButton::Auxiliary,
                            winit::event::MouseButton::Back => ServoMouseButton::Back,
                            winit::event::MouseButton::Forward => ServoMouseButton::Forward,
                            winit::event::MouseButton::Other(v) => ServoMouseButton::Other(*v),
                        };
                        ss.active_webview()
                            .notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                                action,
                                btn,
                                pt.into(),
                            )));
                    }
                }

                WindowEvent::MouseWheel { delta, .. } => {
                    if let Some(pt) = self.viewport_point() {
                        let (dx, dy, mode) = match delta {
                            MouseScrollDelta::LineDelta(x, y) => {
                                ((*x as f64) * 38.0, (*y as f64) * 38.0, WheelMode::DeltaLine)
                            }
                            MouseScrollDelta::PixelDelta(d) => (d.x, d.y, WheelMode::DeltaPixel),
                        };
                        ss.active_webview()
                            .notify_input_event(InputEvent::Wheel(WheelEvent::new(
                                WheelDelta {
                                    x: dx,
                                    y: dy,
                                    z: 0.0,
                                    mode,
                                },
                                pt.into(),
                                keyutils::convert_modifiers(self.modifiers),
                            )));
                    }
                }

                WindowEvent::KeyboardInput {
                    event: key_event, ..
                } if self.web_content_focused => {
                    let servo_event =
                        keyutils::keyboard_event_from_winit(key_event, self.modifiers);
                    ss.active_webview()
                        .notify_input_event(InputEvent::Keyboard(servo_event));
                }

                _ => {}
            }
        }

        self.masonry_state
            .handle_window_event(event_loop, window_id, event, &mut *self.app_driver);
    }

    fn device_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        device_id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        self.masonry_state
            .handle_device_event(event_loop, device_id, event, &mut *self.app_driver);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: MasonryUserEvent) {
        self.masonry_state
            .handle_user_event(event_loop, event, &mut *self.app_driver);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Wait);
        self.ensure_servo();

        if let Some(ss) = &mut self.servo_state {
            if let Some(request) = self.nav_request.lock().unwrap().take() {
                match request {
                    NavigationRequest::Navigate(raw_url, search_engine) => {
                        let url = parse_navigation_input(&raw_url, search_engine);
                        match url {
                            Ok(url) => ss.active_webview().load(url),
                            Err(_) => eprintln!("invalid URL or search query: {raw_url}"),
                        }
                    }
                    NavigationRequest::Back => {
                        ss.active_webview().go_back(1);
                    }
                    NavigationRequest::Forward => {
                        ss.active_webview().go_forward(1);
                    }
                    NavigationRequest::Reload => {
                        ss.active_webview().reload();
                    }
                    NavigationRequest::NewTab => ss.new_tab(),
                    NavigationRequest::SelectTab(index) => ss.select_tab(index),
                    NavigationRequest::CloseTab(index) => ss.close_tab(index),
                }
            }

            if let Some([_, _, width, height]) = self.masonry_state.external_rect() {
                ss.resize(PhysicalSize::new(width, height));
            }

            ss.servo.spin_event_loop();
            ss.active_webview().paint();
            if let Some(texture) = ss.take_frame() {
                let size = texture.size();
                eprintln!(
                    "[aurum/render] frame ready: {}x{} ({:?})",
                    size.width,
                    size.height,
                    match &ss.pipeline {
                        Pipeline::Gpu(_) => "gpu-import",
                        Pipeline::Cpu(_) => "cpu-readback",
                    }
                );
                self.masonry_state.set_external_texture(Some(texture));
                self.masonry_state.request_redraw();
                let summary = ss.status.summary();
                self.status_tx.send_if_modified(|status| {
                    let changed = *status != summary;
                    if changed {
                        status.clone_from(&summary);
                    }
                    changed
                });
            } else if std::env::var_os("AURUM_FRAME_TRACE").is_some() {
                eprintln!("[aurum/render] Servo paint produced no capturable frame");
            }
        }

        self.masonry_state.handle_about_to_wait(event_loop);
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: winit::event::StartCause) {
        self.masonry_state.handle_new_events(event_loop, cause);
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.masonry_state.handle_exiting(event_loop);
    }

    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.masonry_state.handle_memory_warning(event_loop);
    }
}

fn parse_navigation_input(
    input: &str,
    search_engine: SearchEngine,
) -> Result<Url, url::ParseError> {
    let input = input.trim();

    if input.contains("://")
        || input.starts_with("about:")
        || input.starts_with("data:")
        || input.starts_with("file:")
    {
        return Url::parse(input);
    }

    let looks_like_host = !input.chars().any(char::is_whitespace)
        && (input.contains('.')
            || input.starts_with("localhost:")
            || input.starts_with("127.0.0.1:")
            || input.starts_with("[::1]:"));

    if looks_like_host {
        Url::parse(&format!("https://{input}"))
    } else {
        search_engine.search_url(input)
    }
}

#[cfg(test)]
mod navigation_url_tests {
    use super::{SearchEngine, parse_navigation_input};

    #[test]
    fn adds_https_to_bare_domains() {
        assert_eq!(
            parse_navigation_input("google.com", SearchEngine::Brave)
                .unwrap()
                .as_str(),
            "https://google.com/"
        );
    }

    #[test]
    fn trims_pasted_whitespace() {
        assert_eq!(
            parse_navigation_input("  https://example.com/path  ", SearchEngine::Brave)
                .unwrap()
                .as_str(),
            "https://example.com/path"
        );
    }

    #[test]
    fn preserves_explicit_http_and_https_schemes() {
        assert_eq!(
            parse_navigation_input("http://example.com", SearchEngine::Brave)
                .unwrap()
                .scheme(),
            "http"
        );
        assert_eq!(
            parse_navigation_input("https://example.com", SearchEngine::Brave)
                .unwrap()
                .scheme(),
            "https"
        );
    }

    #[test]
    fn searches_plain_text_with_selected_engine() {
        let url =
            parse_navigation_input("rust programming language", SearchEngine::Ecosia).unwrap();
        assert_eq!(url.host_str(), Some("www.ecosia.org"));
        assert_eq!(
            url.query_pairs().find(|(key, _)| key == "q").unwrap().1,
            "rust programming language"
        );
    }

    #[test]
    fn searches_single_word_instead_of_treating_it_as_a_hostname() {
        let url = parse_navigation_input("cats", SearchEngine::Brave).unwrap();
        assert_eq!(url.host_str(), Some("search.brave.com"));
    }

    #[test]
    fn supports_localhost_ports_without_a_scheme() {
        assert_eq!(
            parse_navigation_input("localhost:8080", SearchEngine::Brave)
                .unwrap()
                .as_str(),
            "https://localhost:8080/"
        );
    }
}

fn main() -> Result<(), EventLoopError> {
    aws_lc_rs::default_provider()
        .install_default()
        .expect("failed to install rustls crypto provider");

    let initial_url = demo_support::resolve_initial_url(env!("CARGO_MANIFEST_DIR"))
        .expect("failed to resolve initial URL");

    let dns_mode = std::env::var("AURUM_DNS_MODE").unwrap_or_else(|_| "quad9".to_owned());
    let dns_proxy = match dns_mode.to_ascii_lowercase().as_str() {
        "system" => {
            eprintln!("[aurum/dns] using system DNS because AURUM_DNS_MODE=system");
            None
        }
        "quad9" => Some(
            DnsProxy::start()
                .unwrap_or_else(|error| panic!("could not start encrypted Quad9 DNS: {error}")),
        ),
        other => panic!("unsupported AURUM_DNS_MODE={other}; use 'quad9' or 'system'"),
    };
    let dns_proxy_uri = dns_proxy.as_ref().map(DnsProxy::proxy_uri);

    #[cfg(target_os = "windows")]
    unsafe {
        std::env::set_var("WGPU_BACKEND", "dx12");
    }

    let (status_tx, status_rx) = watch::channel(String::from("Servo loading…"));
    let nav_request: Arc<Mutex<Option<NavigationRequest>>> = Default::default();

    let app_state = AppState {
        nav_input: initial_url.to_string(),
        status: String::from("Servo loading…"),
        search_engine: SearchEngine::Brave,
        tabs: vec!["Tab 1".to_owned()],
        active_tab: 0,
        settings_open: false,
    };

    let window_options = WindowOptions::new("Aurum Browser")
        .with_initial_inner_size(LogicalSize::new(
            demo_support::WINDOW_WIDTH,
            demo_support::WINDOW_HEIGHT,
        ))
        .with_min_inner_size(LogicalSize::new(800.0, 600.0));

    let nav_request_for_view = nav_request.clone();
    let xilem = Xilem::new_simple(
        app_state,
        move |state: &mut AppState| {
            app_logic(state, status_rx.clone(), nav_request_for_view.clone())
        },
        window_options,
    );

    let event_loop = EventLoop::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let servo_waker = ProxyWaker(proxy.clone());
    let (driver, windows) =
        xilem.into_driver_and_windows(move |event| proxy.send_event(event).map_err(|e| e.0));

    let masonry_state =
        MasonryState::new(event_loop.create_proxy(), windows, default_property_set());

    let mut app = ServoXilemApp {
        masonry_state,
        app_driver: Box::new(driver),
        servo_state: None,
        status_tx,
        nav_request,
        initial_url,
        servo_waker,
        servo_failed: false,
        dns_proxy_uri,
        _dns_proxy: dns_proxy,
        cursor_position: PhysicalPosition::new(0.0, 0.0),
        modifiers: ModifiersState::default(),
        cursor_in_viewport: false,
        web_content_focused: false,
    };

    event_loop.run_app(&mut app)
}
