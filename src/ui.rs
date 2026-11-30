//! The window, styled like a modern dev tool (Linear, Raycast): dark, compact,
//! thin borders, and a custom title bar merged with the toolbar.

use crate::{Listener, kill_process, list_listeners, memory_bytes, process_dir};
use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Label, Layout, Margin, Rect, ResizeDirection, Response, RichText, Sense, Shadow,
    Stroke, StrokeKind, TextStyle, UiBuilder, ViewportCommand, vec2,
};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

// Palette
const BG: Color32 = Color32::from_rgb(0x0f, 0x10, 0x12);
const SURFACE: Color32 = Color32::from_rgb(0x17, 0x18, 0x1b);
const HOVER: Color32 = Color32::from_rgb(0x1e, 0x1f, 0x23);
const BORDER: Color32 = Color32::from_rgb(0x27, 0x28, 0x2d);
const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe8);
const MUTED: Color32 = Color32::from_rgb(0x8a, 0x8c, 0x93);
const FAINT: Color32 = Color32::from_rgb(0x60, 0x62, 0x69);
const ACCENT: Color32 = Color32::from_rgb(0x5e, 0x6a, 0xd2);
const DANGER: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
const DANGER_TEXT: Color32 = Color32::from_rgb(0xff, 0x95, 0x92);

// Sizes
const RADIUS: u8 = 6;
const WINDOW_RADIUS: u8 = 10;
const PAD: f32 = 16.0;
const TITLEBAR_H: f32 = 44.0;
const HEADER_H: f32 = 32.0;
const ROW_H: f32 = 48.0;
const STATUS_H: f32 = 28.0;
const PORT_W: f32 = 96.0;
const MEM_W: f32 = 100.0;
const PID_W: f32 = 110.0;
const ACTION_W: f32 = 80.0;

pub struct App {
    /// The list of listeners, or the error from loading it.
    listeners: Result<Vec<Listener>, String>,
    /// PID, port and description of the row waiting for kill confirmation.
    confirm_kill: Option<(u32, u16, String)>,
    /// Error from the last kill attempt.
    kill_error: Option<String>,
    /// When to reload the list again after a kill (processes take a moment to exit).
    refresh_at: Option<Instant>,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        load_fonts(ctx);
        ctx.all_styles_mut(|style| {
            style.visuals = visuals();
            style.text_styles = [
                (TextStyle::Small, FontId::proportional(11.5)),
                (TextStyle::Body, FontId::proportional(13.0)),
                (TextStyle::Button, FontId::proportional(13.0)),
                (TextStyle::Heading, FontId::proportional(16.0)),
                (TextStyle::Monospace, FontId::monospace(12.5)),
            ]
            .into();
            style.spacing.item_spacing = vec2(8.0, 8.0);
            style.spacing.button_padding = vec2(10.0, 4.0);
        });

        App {
            listeners: list_listeners(),
            confirm_kill: None,
            kill_error: None,
            refresh_at: None,
        }
    }
}

impl eframe::App for App {
    /// Transparent, so the rounded window corners we paint show through.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if let Some(at) = self.refresh_at {
            let now = Instant::now();
            if now >= at {
                self.listeners = list_listeners();
                self.refresh_at = None;
            } else {
                // egui only redraws on input, so ask for a redraw when the time is up.
                ui.ctx().request_repaint_after(at - now);
            }
        }

        // We draw the whole window ourselves (no OS title bar): background,
        // rounded corners and border, plus resize handles on the edges.
        let ctx = ui.ctx().clone();
        // Redraw every second so the memory column stays live.
        ctx.request_repaint_after(Duration::from_secs(1));
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let window = ui.max_rect();
        let radius = if maximized { 0 } else { WINDOW_RADIUS };
        ui.painter().rect(
            window,
            radius,
            BG,
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        );
        let on_edge = !maximized && resize_edges(&ctx, window);

        let list: &[Listener] = self.listeners.as_deref().unwrap_or(&[]);
        let mut refresh = false;
        let mut kill = None;
        let mut dismiss = false;

        egui::Panel::top("titlebar")
            .exact_size(TITLEBAR_H)
            .frame(Frame::new())
            .show_separator_line(false)
            .show(ui, |ui| refresh = titlebar(ui, maximized, on_edge));

        egui::Panel::bottom("status")
            .exact_size(STATUS_H)
            .frame(Frame::new())
            .show_separator_line(false)
            .show(ui, |ui| status_bar(ui, list.len()));

        egui::CentralPanel::default()
            .frame(Frame::new())
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if let Err(e) = &self.listeners {
                    error_banner(ui, e, false);
                }
                if let Some(e) = &self.kill_error {
                    dismiss = error_banner(ui, e, true);
                }
                if list.is_empty() {
                    if self.listeners.is_ok() {
                        refresh |= empty_state(ui);
                    }
                    return;
                }
                kill = table(ui, list);
            });

        if refresh {
            self.listeners = list_listeners();
            self.kill_error = None;
        }
        if dismiss {
            self.kill_error = None;
        }
        if kill.is_some() {
            self.confirm_kill = kill;
        }

        if let Some((pid, port, text)) = self.confirm_kill.clone() {
            let mut confirmed = false;
            let mut cancelled = false;

            let modal = egui::Modal::new(egui::Id::unique("confirm_kill"))
                .frame(
                    Frame::new()
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(WINDOW_RADIUS)
                        .inner_margin(Margin::same(20))
                        .shadow(Shadow {
                            offset: [0, 8],
                            blur: 28,
                            spread: 0,
                            color: Color32::from_black_alpha(140),
                        }),
                )
                .backdrop_color(Color32::from_black_alpha(150))
                .show(ui.ctx(), |ui| {
                    ui.set_width(380.0);
                    ui.label(RichText::new("Kill process?").size(15.0).family(bold()));
                    ui.add_space(2.0);
                    ui.label(RichText::new(format!("This sends SIGTERM to {text}.")).color(MUTED));
                    ui.add_space(18.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        confirmed = btn_danger(ui, "Kill process").clicked();
                        cancelled = btn_secondary(ui, "Cancel").clicked();
                    });
                });

            if confirmed {
                self.confirm_kill = None;
                // The table may be minutes old and PIDs get reused after a process
                // exits, so check again right before killing.
                let still_listening = matches!(
                    list_listeners(),
                    Ok(ls) if ls.iter().any(|l| l.pid == Some(pid) && l.port == port)
                );
                self.kill_error = if still_listening {
                    kill_process(pid).err()
                } else {
                    Some(format!(
                        "PID {pid} no longer listens on port {port}, nothing killed"
                    ))
                };
                self.listeners = list_listeners();
                // ponytail: one delayed reload; slow-exiting processes still need Refresh.
                self.refresh_at = Some(Instant::now() + Duration::from_millis(500));
            } else if cancelled || modal.should_close() {
                self.confirm_kill = None;
            }
        }
    }
}

/// App name on the left; Refresh and the window buttons on the right.
/// The empty space drags the window, double-click maximizes. Returns true on Refresh.
fn titlebar(ui: &mut egui::Ui, maximized: bool, on_edge: bool) -> bool {
    let rect = ui.max_rect();
    let ctx = ui.ctx().clone();

    // Registered first, so the buttons added later sit on top and get their clicks.
    let bar = ui.interact(rect, egui::Id::unique("titlebar"), Sense::click_and_drag());
    if bar.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if bar.drag_started() && !on_edge {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, BORDER),
    );

    let mut refresh = false;
    let inner = rect.shrink2(vec2(PAD, 0.0));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            // Small accent mark as the app "logo".
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().rect_filled(dot, 3, ACCENT);
            ui.label(RichText::new("portkill").family(bold()));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if window_button(ui, Glyph::Close) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                if window_button(ui, Glyph::Maximize) {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                if window_button(ui, Glyph::Minimize) {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                ui.add_space(12.0);
                refresh = btn_secondary(ui, "Refresh").clicked();
            });
        },
    );
    refresh
}

enum Glyph {
    Minimize,
    Maximize,
    Close,
}

/// A 28x28 window control, drawn with lines so it doesn't depend on font glyphs.
fn window_button(ui: &mut egui::Ui, glyph: Glyph) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered();
    if hovered {
        let fill = if matches!(glyph, Glyph::Close) {
            DANGER
        } else {
            HOVER
        };
        ui.painter().rect_filled(rect, RADIUS, fill);
    }
    let stroke = Stroke::new(1.2, if hovered { TEXT } else { MUTED });
    let c = rect.center();
    let s = 4.5;
    let p = ui.painter();
    match glyph {
        Glyph::Minimize => {
            p.line_segment([c + vec2(-s, 0.0), c + vec2(s, 0.0)], stroke);
        }
        Glyph::Maximize => {
            let square = Rect::from_center_size(c, vec2(2.0 * s, 2.0 * s));
            p.rect_stroke(square, 1, stroke, StrokeKind::Inside);
        }
        Glyph::Close => {
            p.line_segment([c + vec2(-s, -s), c + vec2(s, s)], stroke);
            p.line_segment([c + vec2(-s, s), c + vec2(s, -s)], stroke);
        }
    }
    resp.clicked()
}

/// Without an OS title bar the window has no resize borders, so we make our own:
/// near an edge, show a resize cursor and start a resize on mouse down.
/// Returns true if the pointer is on an edge.
fn resize_edges(ctx: &egui::Context, window: Rect) -> bool {
    let Some(pos) = ctx.pointer_hover_pos() else {
        return false;
    };
    let m = 6.0;
    let left = pos.x < window.left() + m;
    let right = pos.x > window.right() - m;
    let top = pos.y < window.top() + m;
    let bottom = pos.y > window.bottom() - m;

    use ResizeDirection as D;
    let (dir, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNorthWest),
        (_, true, true, _) => (D::NorthEast, CursorIcon::ResizeNorthEast),
        (true, _, _, true) => (D::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeSouthEast),
        (true, _, _, _) => (D::West, CursorIcon::ResizeWest),
        (_, true, _, _) => (D::East, CursorIcon::ResizeEast),
        (_, _, true, _) => (D::North, CursorIcon::ResizeNorth),
        (_, _, _, true) => (D::South, CursorIcon::ResizeSouth),
        _ => return false,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
    true
}

/// Sticky header + scrolling rows. Returns the row whose Kill was clicked.
fn table(ui: &mut egui::Ui, list: &[Listener]) -> Option<(u32, u16, String)> {
    // Header
    let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_H), Sense::hover());
    ui.painter().rect_filled(header, 0, SURFACE);
    ui.painter().hline(
        header.x_range(),
        header.bottom() - 0.5,
        Stroke::new(1.0, BORDER),
    );
    let [port, process, mem, pid, _] = columns(header);
    for (rect, title) in [
        (port, "PORT"),
        (process, "PROCESS"),
        (mem, "MEMORY"),
        (pid, "PID"),
    ] {
        cell(
            ui,
            rect,
            RichText::new(title).small().family(bold()).color(FAINT),
        );
    }

    // Rows
    let mut kill = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for l in list {
                let (row, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                if ui.rect_contains_pointer(row) {
                    ui.painter().rect_filled(row, 0, HOVER);
                }
                ui.painter().hline(
                    row.x_range(),
                    row.bottom() - 0.5,
                    Stroke::new(1.0, BORDER.gamma_multiply(0.6)),
                );

                let [port, process, mem, pid_rect, action] = columns(row);
                let name = l.process.as_deref().unwrap_or("unknown");
                cell(
                    ui,
                    port,
                    RichText::new(l.port.to_string()).monospace().color(TEXT),
                );
                // Name on top, the folder it runs in underneath.
                match l.pid.and_then(process_dir) {
                    // Two lines, centered in the row: 16px name + 14px folder.
                    Some(dir) => {
                        let text = process.shrink2(vec2(0.0, (ROW_H - 32.0) / 2.0));
                        ui.scope_builder(
                            UiBuilder::new()
                                .max_rect(text)
                                .layout(Layout::top_down(Align::Min)),
                            |ui| {
                                ui.add(Label::new(RichText::new(name).color(TEXT)).truncate());
                                ui.add(
                                    Label::new(RichText::new(dir).small().color(FAINT)).truncate(),
                                )
                                .on_hover_text("Working directory");
                            },
                        );
                    }
                    None => cell(ui, process, RichText::new(name).color(TEXT)),
                }
                // ponytail: reads /proc on every redraw; cheap for a few dozen rows.
                let mem_text = l
                    .pid
                    .and_then(memory_bytes)
                    .map_or("-".into(), format_bytes);
                cell(ui, mem, RichText::new(mem_text).monospace().color(TEXT));
                let pid_text = l.pid.map_or("-".to_string(), |p| p.to_string());
                cell(
                    ui,
                    pid_rect,
                    RichText::new(pid_text).monospace().color(MUTED),
                );

                if let Some(pid) = l.pid {
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(action)
                            .layout(Layout::right_to_left(Align::Center)),
                        |ui| {
                            if btn_ghost_danger(ui, "Kill").clicked() {
                                let text = format!("{name} (PID {pid}) on port {}", l.port);
                                kill = Some((pid, l.port, text));
                            }
                        },
                    );
                }
            }
        });
    kill
}

/// Split a row into [port, process, memory, pid, action] column rects.
fn columns(row: Rect) -> [Rect; 5] {
    let r = row.shrink2(vec2(PAD, 0.0));
    let process_w = (r.width() - PORT_W - MEM_W - PID_W - ACTION_W).max(80.0);
    let mut x = r.left();
    let mut take = |w: f32| {
        let col = Rect::from_x_y_ranges(x..=x + w, r.y_range());
        x += w;
        col
    };
    [
        take(PORT_W),
        take(process_w),
        take(MEM_W),
        take(PID_W),
        take(ACTION_W),
    ]
}

/// 51200 KiB -> "50.0 MB". Uses 1024 steps, like `top` and System Monitor.
fn format_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else {
        format!("{mb:.1} MB")
    }
}

/// Left-aligned, vertically centered text inside `rect`, cut off with "…" if too long.
fn cell(ui: &mut egui::Ui, rect: Rect, text: RichText) {
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| ui.add(Label::new(text).truncate()),
    );
}

fn status_bar(ui: &mut egui::Ui, count: usize) {
    let rect = ui.max_rect();
    ui.painter()
        .hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, BORDER));
    let inner = rect.shrink2(vec2(PAD, 0.0));
    let ports = if count == 1 { "port" } else { "ports" };
    cell(
        ui,
        inner,
        RichText::new(format!("{count} listening {ports}  ·  your processes only"))
            .small()
            .color(FAINT),
    );
}

/// A full-width red strip. With `dismissable`, adds a Dismiss button; returns true if clicked.
fn error_banner(ui: &mut egui::Ui, text: &str, dismissable: bool) -> bool {
    let mut dismissed = false;
    let resp = Frame::new()
        .fill(DANGER.gamma_multiply(0.12))
        .inner_margin(Margin::symmetric(PAD as i8, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(Label::new(RichText::new(text).color(DANGER_TEXT)).truncate());
                if dismissable {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        dismissed = btn_ghost(ui, "Dismiss").clicked();
                    });
                }
            });
        })
        .response;
    let r = resp.rect;
    ui.painter().hline(
        r.x_range(),
        r.bottom() - 0.5,
        Stroke::new(1.0, DANGER.gamma_multiply(0.3)),
    );
    dismissed
}

/// Returns true if Refresh was clicked.
fn empty_state(ui: &mut egui::Ui) -> bool {
    let mut refresh = false;
    ui.add_space(ui.available_height() * 0.3);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new("No listening ports")
                .size(15.0)
                .family(bold()),
        );
        ui.add_space(4.0);
        ui.label(RichText::new("None of your processes are listening on TCP.").color(MUTED));
        ui.add_space(16.0);
        refresh = btn_secondary(ui, "Refresh").clicked();
    });
    refresh
}

// Buttons. Each look is (background, text, border), for the normal and hovered state.
type Look = (Color32, Color32, Color32);

fn btn_secondary(ui: &mut egui::Ui, text: &str) -> Response {
    btn(ui, text, (SURFACE, TEXT, BORDER), (HOVER, TEXT, BORDER))
}

fn btn_danger(ui: &mut egui::Ui, text: &str) -> Response {
    let hover = DANGER.lerp_to_gamma(Color32::BLACK, 0.12);
    let none = Color32::TRANSPARENT;
    btn(
        ui,
        text,
        (DANGER, Color32::WHITE, none),
        (hover, Color32::WHITE, none),
    )
}

fn btn_ghost(ui: &mut egui::Ui, text: &str) -> Response {
    let none = Color32::TRANSPARENT;
    btn(ui, text, (none, MUTED, none), (HOVER, TEXT, none))
}

fn btn_ghost_danger(ui: &mut egui::Ui, text: &str) -> Response {
    let none = Color32::TRANSPARENT;
    btn(
        ui,
        text,
        (none, MUTED, none),
        (DANGER.gamma_multiply(0.15), DANGER_TEXT, none),
    )
}

fn btn(ui: &mut egui::Ui, text: &str, normal: Look, hover: Look) -> Response {
    // `scope` lets us change the style for just this one button.
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for (state, (bg, fg, border)) in [
            (&mut w.inactive, normal),
            (&mut w.hovered, hover),
            (&mut w.active, hover),
        ] {
            state.weak_bg_fill = bg;
            state.bg_fill = bg;
            state.fg_stroke = Stroke::new(1.0, fg);
            state.bg_stroke = Stroke::new(1.0, border);
            state.corner_radius = CornerRadius::same(RADIUS);
            state.expansion = 0.0;
        }
        ui.add(Button::new(RichText::new(text).family(bold())).min_size(vec2(0.0, 28.0)))
            .on_hover_cursor(CursorIcon::PointingHand)
    })
    .inner
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.faint_bg_color = SURFACE;
    v.extreme_bg_color = BG;
    v.error_fg_color = DANGER_TEXT;
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.4);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(WINDOW_RADIUS);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v
}

fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Use the system's sans and monospace fonts (via fontconfig) instead of egui's
/// built-in ones. Falls back to egui's fonts if `fc-match` or a file is missing.
fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // The "bold" family must always exist, or egui panics when it's used.
    let proportional = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(bold(), proportional);

    for (pattern, family) in [
        ("sans-serif", FontFamily::Proportional),
        ("sans-serif:semibold", bold()),
        ("monospace", FontFamily::Monospace),
    ] {
        let Some(bytes) = system_font(pattern) else {
            continue;
        };
        fonts
            .font_data
            .insert(pattern.to_string(), Arc::new(FontData::from_owned(bytes)));
        if let Some(list) = fonts.families.get_mut(&family) {
            list.insert(0, pattern.to_string());
        }
    }
    ctx.set_fonts(fonts);
}

fn system_font(pattern: &str) -> Option<Vec<u8>> {
    let out = Command::new("fc-match")
        .args(["-f", "%{file}", pattern])
        .output()
        .ok()?;
    std::fs::read(String::from_utf8(out.stdout).ok()?).ok()
}

/// Renders the window off-screen to `target/screenshots/*.png`, to check the design
/// without opening a real window. Run with: `cargo test -j 2 -- --ignored screenshots`
#[cfg(test)]
mod screenshots {
    use super::*;
    use crate::parse_ss;
    use egui_kittest::kittest::Queryable;

    const SAMPLE: &str = r#"LISTEN 0 511 127.0.0.1:3000 0.0.0.0:* users:(("node",pid=48213,fd=22))
LISTEN 0 244 127.0.0.1:5432 0.0.0.0:* users:(("postgres",pid=1290,fd=7))
LISTEN 0 511 [::1]:5173 [::]:* users:(("vite",pid=51877,fd=31))
LISTEN 0 511 127.0.0.1:6379 0.0.0.0:* users:(("redis-server",pid=1312,fd=6))
LISTEN 0 128 0.0.0.0:8000 0.0.0.0:* users:(("python3",pid=60022,fd=3))
LISTEN 0 4096 0.0.0.0:8080 0.0.0.0:* users:(("docker-proxy",pid=2231,fd=4))
LISTEN 0 512 127.0.0.1:39195 0.0.0.0:* users:(("claude",pid=1687591,fd=23))
"#;

    fn shot(name: &str, setup: impl FnOnce(&mut App)) {
        let mut harness = egui_kittest::Harness::builder()
            .with_size([760.0, 540.0])
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        setup(harness.state_mut());
        harness.run_steps(4);
        let image = harness.render().expect("render failed");
        std::fs::create_dir_all("target/screenshots").unwrap();
        image
            .save(format!("target/screenshots/{name}.png"))
            .unwrap();
    }

    /// Clicks a real Kill button and checks the dialog opens. Never clicks
    /// "Kill process", so nothing gets signalled.
    #[test]
    fn kill_button_opens_confirm_dialog() {
        let mut harness = egui_kittest::Harness::builder()
            .with_size([760.0, 540.0])
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        harness.state_mut().listeners = Ok(parse_ss(SAMPLE));
        harness.run_steps(2);
        assert!(harness.state().confirm_kill.is_none());

        // Rows are sorted by port, so the first Kill belongs to node on 3000.
        harness.get_all_by_label("Kill").next().unwrap().click();
        harness.run_steps(2);

        assert_eq!(
            harness.state().confirm_kill.as_ref().map(|c| (c.0, c.1)),
            Some((48213, 3000))
        );
        harness.get_by_label("Kill process"); // panics if the dialog isn't shown
        harness.get_by_label("Cancel").click();
        harness.run_steps(2);
        assert!(harness.state().confirm_kill.is_none());
    }

    #[test]
    #[ignore = "renders PNGs; run explicitly"]
    fn screenshots() {
        shot("main", |app| {
            let mut list = parse_ss(SAMPLE);
            // A real PID, so the memory column shows a live value.
            list[0].pid = Some(std::process::id());
            app.listeners = Ok(list);
        });
        shot("error", |app| {
            app.listeners = Ok(parse_ss(SAMPLE));
            app.kill_error =
                Some("Failed to kill PID 1290: kill: (1290): Operation not permitted".into());
        });
        shot("empty", |app| app.listeners = Ok(vec![]));
    }
}
