//! Phials-inspired 3-pane dark UI for portkill, rendered with custom egui chrome.

use crate::{Listener, kill_process, list_listeners, memory_bytes, process_cmdline, process_dir};
use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Label, Layout, Margin, Pos2, Rect, ResizeDirection, Response,
    RichText, Sense, Shadow, Stroke, StrokeKind, TextEdit, TextStyle, UiBuilder, ViewportCommand,
    vec2,
};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

// Palette (obsidian dark theme inspired by Phials)
const BG: Color32 = Color32::from_rgb(0x0d, 0x0e, 0x10);
const RAIL_BG: Color32 = Color32::from_rgb(0x10, 0x11, 0x14);
const SIDEBAR_BG: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
const SURFACE: Color32 = Color32::from_rgb(0x18, 0x19, 0x1d);
const HOVER: Color32 = Color32::from_rgb(0x1f, 0x21, 0x27);
const SELECTED: Color32 = Color32::from_rgb(0x1b, 0x22, 0x32);
const BORDER: Color32 = Color32::from_rgb(0x23, 0x25, 0x2b);
const TEXT: Color32 = Color32::from_rgb(0xe7, 0xe8, 0xeb);
const MUTED: Color32 = Color32::from_rgb(0x8c, 0x90, 0x97);
const FAINT: Color32 = Color32::from_rgb(0x58, 0x5c, 0x64);

const ACCENT: Color32 = Color32::from_rgb(0x2f, 0x6f, 0xeb);
const ACCENT_HOVER: Color32 = Color32::from_rgb(0x3b, 0x7b, 0xf5);
const TAG_BLUE_BG: Color32 = Color32::from_rgb(0x16, 0x24, 0x3d);
const TAG_BLUE_FG: Color32 = Color32::from_rgb(0x68, 0xa7, 0xff);
const TAG_GREEN_BG: Color32 = Color32::from_rgb(0x13, 0x2a, 0x20);
const TAG_GREEN_FG: Color32 = Color32::from_rgb(0x4a, 0xde, 0x80);
const TAG_AMBER_BG: Color32 = Color32::from_rgb(0x2a, 0x20, 0x12);
const TAG_AMBER_FG: Color32 = Color32::from_rgb(0xfb, 0xbf, 0x24);
const TAG_PURPLE_BG: Color32 = Color32::from_rgb(0x23, 0x1a, 0x36);
const TAG_PURPLE_FG: Color32 = Color32::from_rgb(0xa7, 0x8b, 0xfa);

const DANGER: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
const DANGER_TEXT: Color32 = Color32::from_rgb(0xff, 0x95, 0x92);

// Sizes
const RADIUS: u8 = 6;
const WINDOW_RADIUS: u8 = 10;
const PAD: f32 = 14.0;
const TITLEBAR_H: f32 = 40.0;
const TOOLBAR_H: f32 = 40.0;
const HEADER_H: f32 = 30.0;
const GROUP_H: f32 = 30.0;
const ROW_H: f32 = 44.0;
const STATUS_H: f32 = 26.0;
const RAIL_W: f32 = 40.0;
const SIDEBAR_W: f32 = 196.0;
const INSPECTOR_W: f32 = 288.0;
const PORT_W: f32 = 90.0;
const KIND_W: f32 = 96.0;
const MEM_W: f32 = 86.0;
const PID_W: f32 = 76.0;
const ACTION_W: f32 = 58.0;

// Lucide icon codepoints (from lucide-static 1.84.0)
const ICON_PANEL_LEFT: char = '\u{e12a}';
const ICON_PANEL_RIGHT: char = '\u{e431}';
const ICON_LAYERS: char = '\u{e529}';
const ICON_GLOBE: char = '\u{e0e8}';
const ICON_DATABASE: char = '\u{e0ad}';
const ICON_BOX: char = '\u{e061}';
const ICON_TERMINAL: char = '\u{e181}';
const ICON_LAYOUT_GRID: char = '\u{e0ff}';
const ICON_LIST: char = '\u{e106}';
const ICON_SEARCH: char = '\u{e151}';
const ICON_REFRESH: char = '\u{e145}';
const ICON_CHEVRON_DOWN: char = '\u{e06d}';
const ICON_CHEVRON_RIGHT: char = '\u{e06f}';
const ICON_ACTIVITY: char = '\u{e038}';
const ICON_X: char = '\u{e1b2}';
const ICON_MINUS: char = '\u{e11c}';
const ICON_SQUARE: char = '\u{e167}';

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Web = 0,
    Data = 1,
    Container = 2,
    System = 3,
}

impl Category {
    const ALL: [Category; 4] = [
        Category::Web,
        Category::Data,
        Category::Container,
        Category::System,
    ];

    fn classify(l: &Listener) -> Self {
        let name = l
            .process
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "postgres" | "mysqld" | "mariadbd" | "redis-server" | "mongod" | "memcached"
        ) || matches!(l.port, 5432 | 3306 | 6379 | 27017 | 11211 | 9200)
        {
            return Category::Data;
        }
        if name.contains("docker")
            || name.contains("containerd")
            || name.contains("podman")
            || matches!(name.as_str(), "envoy" | "haproxy" | "traefik")
        {
            return Category::Container;
        }
        if matches!(
            name.as_str(),
            "node"
                | "vite"
                | "bun"
                | "deno"
                | "python"
                | "python3"
                | "uvicorn"
                | "gunicorn"
                | "ruby"
                | "php"
                | "nginx"
                | "caddy"
                | "httpd"
                | "apache2"
        ) || matches!(l.port, 80 | 443 | 3000..=3999 | 4000..=4999 | 5173 | 8000..=8999)
        {
            return Category::Web;
        }
        Category::System
    }

    fn group_title(self) -> &'static str {
        match self {
            Category::Web => "Web & Runtimes",
            Category::Data => "Data & Cache",
            Category::Container => "Containers & Proxy",
            Category::System => "System & Tools",
        }
    }

    fn kind_label(self) -> &'static str {
        match self {
            Category::Web => "Runtime",
            Category::Data => "Database",
            Category::Container => "Proxy",
            Category::System => "Service",
        }
    }

    fn colors(self) -> (Color32, Color32) {
        match self {
            Category::Web => (TAG_BLUE_BG, TAG_BLUE_FG),
            Category::Data => (TAG_AMBER_BG, TAG_AMBER_FG),
            Category::Container => (TAG_GREEN_BG, TAG_GREEN_FG),
            Category::System => (TAG_PURPLE_BG, TAG_PURPLE_FG),
        }
    }

    fn icon(self) -> char {
        match self {
            Category::Web => ICON_GLOBE,
            Category::Data => ICON_DATABASE,
            Category::Container => ICON_BOX,
            Category::System => ICON_TERMINAL,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavView {
    All,
    Category(Category),
    HighMemory,
}

impl NavView {
    fn matches(self, l: &Listener) -> bool {
        match self {
            NavView::All => true,
            NavView::Category(cat) => Category::classify(l) == cat,
            NavView::HighMemory => l
                .pid
                .and_then(memory_bytes)
                .is_some_and(|b| b >= 50 * 1024 * 1024),
        }
    }
}

pub struct App {
    /// The list of listeners, or the error from loading it.
    listeners: Result<Vec<Listener>, String>,
    /// PID, port and description of the row waiting for kill confirmation.
    confirm_kill: Option<(u32, u16, String)>,
    /// Error from the last kill attempt.
    kill_error: Option<String>,
    /// When to reload the list again after a kill (processes take a moment to exit).
    refresh_at: Option<Instant>,
    /// Layout & filter state.
    show_sidebar: bool,
    show_inspector: bool,
    active_view: NavView,
    group_by_category: bool,
    search_query: String,
    selected: Option<(u32, u16)>,
    collapsed_groups: [bool; 4],
    nav_views_open: bool,
    nav_cats_open: bool,
    nav_layouts_open: bool,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        load_fonts(ctx);
        ctx.all_styles_mut(|style| {
            style.visuals = visuals();
            style.text_styles = [
                (TextStyle::Small, FontId::proportional(11.0)),
                (TextStyle::Body, FontId::proportional(12.0)),
                (TextStyle::Button, FontId::proportional(12.0)),
                (TextStyle::Heading, FontId::proportional(15.0)),
                (TextStyle::Monospace, FontId::monospace(11.5)),
            ]
            .into();
            style.spacing.item_spacing = vec2(8.0, 6.0);
            style.spacing.button_padding = vec2(9.0, 3.0);
        });

        App {
            listeners: list_listeners(),
            confirm_kill: None,
            kill_error: None,
            refresh_at: None,
            show_sidebar: true,
            show_inspector: true,
            active_view: NavView::All,
            group_by_category: true,
            search_query: String::new(),
            selected: None,
            collapsed_groups: [false; 4],
            nav_views_open: true,
            nav_cats_open: true,
            nav_layouts_open: true,
        }
    }

    fn filtered_listeners(&self) -> Vec<Listener> {
        let list = self.listeners.as_deref().unwrap_or(&[]);
        let query = self.search_query.trim().to_ascii_lowercase();
        list.iter()
            .filter(|l| self.active_view.matches(l))
            .filter(|l| {
                if query.is_empty() {
                    return true;
                }
                let port_match = l.port.to_string().contains(&query);
                let proc_match = l
                    .process
                    .as_deref()
                    .is_some_and(|p| p.to_ascii_lowercase().contains(&query));
                let pid_match = l.pid.is_some_and(|p| p.to_string().contains(&query));
                port_match || proc_match || pid_match
            })
            .cloned()
            .collect()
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
                ui.ctx().request_repaint_after(at - now);
            }
        }

        let ctx = ui.ctx().clone();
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

        let total_count = self.listeners.as_deref().map_or(0, |l| l.len());
        let mut refresh = false;
        let mut kill = None;
        let mut dismiss = false;

        egui::Panel::top("titlebar")
            .exact_size(TITLEBAR_H)
            .frame(Frame::new())
            .show_separator_line(false)
            .show(ui, |ui| self.titlebar(ui, maximized, on_edge));

        egui::Panel::bottom("status")
            .exact_size(STATUS_H)
            .frame(Frame::new())
            .show_separator_line(false)
            .show(ui, |ui| {
                let visible = self.filtered_listeners().len();
                status_bar(ui, visible, total_count);
            });

        egui::Panel::left("icon_rail")
            .exact_size(RAIL_W)
            .frame(Frame::new().fill(RAIL_BG))
            .show_separator_line(false)
            .show(ui, |ui| {
                refresh |= self.icon_rail(ui);
            });

        if self.show_sidebar {
            egui::Panel::left("navigator")
                .exact_size(SIDEBAR_W)
                .frame(Frame::new().fill(SIDEBAR_BG))
                .show_separator_line(false)
                .show(ui, |ui| self.navigator_sidebar(ui));
        }

        if self.show_inspector {
            egui::Panel::right("inspector")
                .exact_size(INSPECTOR_W)
                .frame(Frame::new().fill(SIDEBAR_BG))
                .show_separator_line(false)
                .show(ui, |ui| {
                    if let Some(k) = self.inspector_pane(ui) {
                        kill = Some(k);
                    }
                });
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                refresh |= self.center_toolbar(ui);

                if let Err(e) = &self.listeners {
                    error_banner(ui, e, false);
                }
                if let Some(e) = &self.kill_error {
                    dismiss = error_banner(ui, e, true);
                }

                let visible = self.filtered_listeners();
                if visible.is_empty() {
                    if self.listeners.is_ok() {
                        refresh |= self.empty_state(ui, total_count > 0);
                    }
                    return;
                }

                // Keep selection valid so the right inspector always shows a live row.
                if self
                    .selected
                    .is_none_or(|(pid, port)| !visible.iter().any(|l| l.pid == Some(pid) && l.port == port))
                {
                    self.selected = visible.first().and_then(|l| l.pid.map(|p| (p, l.port)));
                }

                if let Some(k) = self.table(ui, &visible) {
                    kill = Some(k);
                }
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

        self.show_kill_modal(ui.ctx());
    }
}

impl App {
    fn show_kill_modal(&mut self, ctx: &egui::Context) {
        let Some((pid, port, text)) = self.confirm_kill.clone() else {
            return;
        };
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
            .show(ctx, |ui| {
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
            self.refresh_at = Some(Instant::now() + Duration::from_millis(500));
        } else if cancelled || modal.should_close() {
            self.confirm_kill = None;
        }
    }

    fn titlebar(&mut self, ui: &mut egui::Ui, maximized: bool, on_edge: bool) {
        let rect = ui.max_rect();
        let ctx = ui.ctx().clone();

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

        let inner = rect.shrink2(vec2(10.0, 0.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                // Phials-style 4-pill brand mark
                let (brand, _) = ui.allocate_exact_size(vec2(34.0, 10.0), Sense::hover());
                let colors = [TAG_BLUE_FG, TAG_GREEN_FG, TAG_AMBER_FG, TAG_PURPLE_FG];
                for (i, c) in colors.into_iter().enumerate() {
                    let x = brand.left() + i as f32 * 8.5;
                    let pill = Rect::from_min_size(Pos2::new(x, brand.center().y - 2.0), vec2(6.0, 4.0));
                    ui.painter().rect_filled(pill, 2, c);
                }
                ui.label(RichText::new("portkill").family(bold()).color(TEXT));
                ui.add_space(10.0);

                if icon_toggle_btn(ui, PanelIcon::Sidebar, self.show_sidebar, "Toggle Navigator") {
                    self.show_sidebar = !self.show_sidebar;
                }
                ui.add_space(6.0);

                // Browser-style view tabs
                for (label, view) in [
                    ("All Ports", NavView::All),
                    ("Web & Dev", NavView::Category(Category::Web)),
                    ("Databases", NavView::Category(Category::Data)),
                ] {
                    if tab_pill(ui, label, self.active_view == view).clicked() {
                        self.active_view = view;
                    }
                }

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
                    ui.add_space(8.0);
                    if icon_toggle_btn(
                        ui,
                        PanelIcon::Inspector,
                        self.show_inspector,
                        "Toggle Inspector",
                    ) {
                        self.show_inspector = !self.show_inspector;
                    }
                });
            },
        );
    }

    fn icon_rail(&mut self, ui: &mut egui::Ui) -> bool {
        let rect = ui.max_rect();
        ui.painter().vline(
            rect.right() - 0.5,
            rect.y_range(),
            Stroke::new(1.0, BORDER),
        );

        let mut refresh = false;
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            if rail_icon(ui, RailGlyph::Ports, self.active_view == NavView::All, "All Ports") {
                self.active_view = NavView::All;
            }
            ui.add_space(4.0);
            if rail_icon(ui, RailGlyph::Group, self.group_by_category, "Group by Category") {
                self.group_by_category = !self.group_by_category;
            }
            ui.add_space(4.0);
            if rail_icon(
                ui,
                RailGlyph::Memory,
                self.active_view == NavView::HighMemory,
                "High Memory",
            ) {
                self.active_view = NavView::HighMemory;
            }
            ui.add_space(4.0);
            if rail_icon(ui, RailGlyph::Refresh, false, "Refresh listeners") {
                refresh = true;
            }
        });
        refresh
    }

    fn navigator_sidebar(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        ui.painter().vline(
            rect.right() - 0.5,
            rect.y_range(),
            Stroke::new(1.0, BORDER),
        );

        let list = self.listeners.as_deref().unwrap_or(&[]);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.label(RichText::new("Navigator").family(bold()).color(TEXT));
            });
            ui.add_space(8.0);

            if sidebar_section_header(ui, "Quick Views", &mut self.nav_views_open) {
                let all_count = list.len();
                let web_count = list
                    .iter()
                    .filter(|l| NavView::Category(Category::Web).matches(l))
                    .count();
                let data_count = list
                    .iter()
                    .filter(|l| NavView::Category(Category::Data).matches(l))
                    .count();
                let mem_count = list
                    .iter()
                    .filter(|l| NavView::HighMemory.matches(l))
                    .count();

                for (label, view, count, icon, color) in [
                    ("All Listening", NavView::All, all_count, ICON_LAYERS, MUTED),
                    ("Web & Dev", NavView::Category(Category::Web), web_count, ICON_GLOBE, TAG_BLUE_FG),
                    ("Databases", NavView::Category(Category::Data), data_count, ICON_DATABASE, TAG_AMBER_FG),
                    ("High Memory", NavView::HighMemory, mem_count, ICON_ACTIVITY, TAG_PURPLE_FG),
                ] {
                    if sidebar_item(ui, label, Some(count), icon, color, self.active_view == view) {
                        self.active_view = view;
                    }
                }
            }

            ui.add_space(8.0);
            if sidebar_section_header(ui, "Categories", &mut self.nav_cats_open) {
                for cat in Category::ALL {
                    let count = list.iter().filter(|l| Category::classify(l) == cat).count();
                    let (_, fg) = cat.colors();
                    let view = NavView::Category(cat);
                    if sidebar_item(
                        ui,
                        cat.group_title(),
                        Some(count),
                        cat.icon(),
                        fg,
                        self.active_view == view,
                    ) {
                        self.active_view = view;
                    }
                }
            }

            ui.add_space(8.0);
            if sidebar_section_header(ui, "Layouts", &mut self.nav_layouts_open) {
                if sidebar_item(
                    ui,
                    "Grouped",
                    None,
                    ICON_LAYOUT_GRID,
                    TAG_BLUE_FG,
                    self.group_by_category,
                ) {
                    self.group_by_category = true;
                }
                if sidebar_item(
                    ui,
                    "Flat Table",
                    None,
                    ICON_LIST,
                    MUTED,
                    !self.group_by_category,
                ) {
                    self.group_by_category = false;
                }
            }
        });
    }

    fn center_toolbar(&mut self, ui: &mut egui::Ui) -> bool {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), TOOLBAR_H), Sense::hover());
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
                ui.spacing_mut().item_spacing.x = 6.0;
                if filter_chip(ui, "By Category", self.group_by_category).clicked() {
                    self.group_by_category = true;
                }
                if filter_chip(ui, "Flat", !self.group_by_category).clicked() {
                    self.group_by_category = false;
                }
                if filter_chip(ui, "High Mem", self.active_view == NavView::HighMemory).clicked() {
                    self.active_view = if self.active_view == NavView::HighMemory {
                        NavView::All
                    } else {
                        NavView::HighMemory
                    };
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    refresh = btn_primary(ui, "Refresh").clicked();

                    Frame::new()
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(RADIUS)
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.set_height(18.0);
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let (ic_rect, _) =
                                    ui.allocate_exact_size(vec2(13.0, 16.0), Sense::hover());
                                paint_icon(ui, ic_rect.center(), ICON_SEARCH, 12.0, FAINT);
                                ui.add_sized(
                                    vec2(136.0, 16.0),
                                    TextEdit::singleline(&mut self.search_query)
                                        .font(FontId::proportional(11.5))
                                        .hint_text(
                                            RichText::new("Filter port or name...")
                                                .size(11.5)
                                                .color(FAINT),
                                        )
                                        .frame(Frame::NONE),
                                );
                            });
                        });
                });
            },
        );
        refresh
    }

    fn table(&mut self, ui: &mut egui::Ui, list: &[Listener]) -> Option<(u32, u16, String)> {
        let (header, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), HEADER_H), Sense::hover());
        ui.painter().rect_filled(header, 0, SIDEBAR_BG);
        ui.painter().hline(
            header.x_range(),
            header.bottom() - 0.5,
            Stroke::new(1.0, BORDER),
        );
        let [port, process, kind, mem, pid, _] = columns(header);
        for (rect, title) in [
            (port, "PORT"),
            (process, "PROCESS"),
            (kind, "KIND"),
            (mem, "MEMORY"),
            (pid, "PID"),
        ] {
            cell(
                ui,
                rect,
                RichText::new(title).small().family(bold()).color(FAINT),
            );
        }

        let mut kill = None;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if self.group_by_category {
                    for cat in Category::ALL {
                        let group: Vec<&Listener> = list
                            .iter()
                            .filter(|l| Category::classify(l) == cat)
                            .collect();
                        if group.is_empty() {
                            continue;
                        }
                        let idx = cat as usize;
                        let collapsed = self.collapsed_groups[idx];
                        if group_header(ui, cat, group.len(), collapsed) {
                            self.collapsed_groups[idx] = !collapsed;
                        }
                        if !collapsed {
                            for l in group {
                                if let Some(k) = self.table_row(ui, l) {
                                    kill = Some(k);
                                }
                            }
                        }
                    }
                } else {
                    for l in list {
                        if let Some(k) = self.table_row(ui, l) {
                            kill = Some(k);
                        }
                    }
                }
            });
        kill
    }

    fn table_row(&mut self, ui: &mut egui::Ui, l: &Listener) -> Option<(u32, u16, String)> {
        let (row, row_resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        let is_selected = self
            .selected
            .is_some_and(|(pid, port)| l.pid == Some(pid) && l.port == port);
        let hovered = ui.rect_contains_pointer(row);

        if is_selected {
            ui.painter().rect_filled(row, 0, SELECTED);
        } else if hovered {
            ui.painter().rect_filled(row, 0, HOVER);
        }
        ui.painter().hline(
            row.x_range(),
            row.bottom() - 0.5,
            Stroke::new(1.0, BORDER.gamma_multiply(0.55)),
        );
        if row_resp.clicked()
            && let Some(pid) = l.pid
        {
            self.selected = Some((pid, l.port));
        }

        let cat = Category::classify(l);
        let (tag_bg, tag_fg) = cat.colors();
        let [port_rect, process_rect, kind_rect, mem_rect, pid_rect, action_rect] = columns(row);
        let name = l.process.as_deref().unwrap_or("unknown");

        // Category Lucide icon + Port
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(port_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (ic_rect, _) = ui.allocate_exact_size(vec2(15.0, 16.0), Sense::hover());
                paint_icon(ui, ic_rect.center(), cat.icon(), 13.5, tag_fg);
                ui.add(Label::new(
                    RichText::new(format!(":{}", l.port)).monospace().color(TEXT),
                ));
            },
        );

        match l.pid.and_then(process_dir) {
            Some(dir) => {
                let text = process_rect.shrink2(vec2(0.0, (ROW_H - 30.0) / 2.0));
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(text)
                        .layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add(Label::new(RichText::new(name).size(12.0).color(TEXT)).truncate());
                        ui.add(
                            Label::new(RichText::new(dir).size(10.5).color(FAINT)).truncate(),
                        )
                        .on_hover_text("Working directory");
                    },
                );
            }
            None => cell(ui, process_rect, RichText::new(name).size(12.0).color(TEXT)),
        }

        let badge_rect = Rect::from_min_size(
            Pos2::new(kind_rect.left(), kind_rect.center().y - 10.0),
            vec2(kind_rect.width(), 20.0),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(badge_rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| badge(ui, cat.kind_label(), tag_bg, tag_fg),
        );

        let mem_text = l
            .pid
            .and_then(memory_bytes)
            .map_or("-".into(), format_bytes);
        cell(ui, mem_rect, RichText::new(mem_text).monospace().color(TEXT));

        let pid_text = l.pid.map_or("-".to_string(), |p| p.to_string());
        cell(ui, pid_rect, RichText::new(pid_text).monospace().color(MUTED));

        let mut kill = None;
        if let Some(pid) = l.pid {
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(action_rect)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| {
                    if btn_ghost_danger(ui, "Kill").clicked() {
                        let text = format!("{name} (PID {pid}) on port {}", l.port);
                        kill = Some((pid, l.port, text));
                    }
                },
            );
        }
        kill
    }

    fn inspector_pane(&mut self, ui: &mut egui::Ui) -> Option<(u32, u16, String)> {
        let rect = ui.max_rect();
        ui.painter().vline(
            rect.left() + 0.5,
            rect.y_range(),
            Stroke::new(1.0, BORDER),
        );

        let selected_listener = self.selected.and_then(|(pid, port)| {
            self.listeners
                .as_deref()
                .ok()
                .and_then(|ls| ls.iter().find(|l| l.pid == Some(pid) && l.port == port))
        });

        let mut kill = None;
        ui.vertical(|ui| {
            // Inspector header strip
            let (hdr, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), TOOLBAR_H), Sense::hover());
            ui.painter().hline(
                hdr.x_range(),
                hdr.bottom() - 0.5,
                Stroke::new(1.0, BORDER),
            );
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(hdr.shrink2(vec2(PAD, 0.0)))
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.label(RichText::new("Inspector").family(bold()).color(TEXT));
                },
            );

            let Some(l) = selected_listener else {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No process selected").color(MUTED));
                });
                return;
            };

            let name = l.process.as_deref().unwrap_or("unknown");
            let cat = Category::classify(l);
            let (tag_bg, tag_fg) = cat.colors();
            let mem_text = l
                .pid
                .and_then(memory_bytes)
                .map_or("-".into(), format_bytes);
            let pid_text = l.pid.map_or("-".to_string(), |p| p.to_string());

            Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
                // Properties grid (Phials style)
                egui::Grid::new("inspector_props")
                    .num_columns(2)
                    .spacing([18.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Port").small().color(MUTED));
                        badge(ui, &format!(":{}", l.port), TAG_BLUE_BG, TAG_BLUE_FG);
                        ui.end_row();

                        ui.label(RichText::new("Kind").small().color(MUTED));
                        badge(ui, cat.kind_label(), tag_bg, tag_fg);
                        ui.end_row();

                        ui.label(RichText::new("PID").small().color(MUTED));
                        ui.label(RichText::new(&pid_text).monospace().color(TEXT));
                        ui.end_row();

                        ui.label(RichText::new("Memory").small().color(MUTED));
                        ui.label(RichText::new(&mem_text).monospace().color(TEXT));
                        ui.end_row();
                    });

                ui.add_space(16.0);
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    ui.cursor().top(),
                    Stroke::new(1.0, BORDER),
                );
                ui.add_space(14.0);

                ui.label(RichText::new(name).size(16.0).family(bold()).color(TEXT));
                if let Some(dir) = l.pid.and_then(process_dir) {
                    ui.add_space(4.0);
                    ui.add(Label::new(RichText::new(dir).small().color(MUTED)).wrap());
                }

                if let Some(cmd) = l.pid.and_then(process_cmdline) {
                    ui.add_space(14.0);
                    ui.label(RichText::new("Command").small().family(bold()).color(FAINT));
                    ui.add_space(6.0);
                    Frame::new()
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(RADIUS)
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                Label::new(RichText::new(cmd).monospace().small().color(MUTED))
                                    .wrap(),
                            );
                        });
                }

                if let Some(pid) = l.pid {
                    ui.add_space(18.0);
                    if btn_danger(ui, "Terminate Process").clicked() {
                        let text = format!("{name} (PID {pid}) on port {}", l.port);
                        kill = Some((pid, l.port, text));
                    }
                }
            });
        });
        kill
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, has_hidden: bool) -> bool {
        let mut refresh = false;
        ui.add_space(ui.available_height() * 0.28);
        ui.vertical_centered(|ui| {
            let title = if has_hidden {
                "No matching ports"
            } else {
                "No listening ports"
            };
            let subtitle = if has_hidden {
                "Try clearing your search or switching views in the Navigator."
            } else {
                "None of your processes are listening on TCP."
            };
            ui.label(RichText::new(title).size(15.0).family(bold()));
            ui.add_space(4.0);
            ui.label(RichText::new(subtitle).color(MUTED));
            ui.add_space(16.0);
            if has_hidden {
                if btn_secondary(ui, "Clear filters").clicked() {
                    self.active_view = NavView::All;
                    self.search_query.clear();
                }
            } else {
                refresh = btn_secondary(ui, "Refresh").clicked();
            }
        });
        refresh
    }
}

fn paint_icon(ui: &egui::Ui, center: Pos2, ch: char, size: f32, color: Color32) {
    ui.painter()
        .text(center, Align2::CENTER_CENTER, ch, FontId::new(size, icons()), color);
}

fn group_header(ui: &mut egui::Ui, cat: Category, count: usize, collapsed: bool) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), GROUP_H), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0, HOVER.gamma_multiply(0.5));
    }
    let inner = rect.shrink2(vec2(PAD, 0.0));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            let chevron = if collapsed {
                ICON_CHEVRON_RIGHT
            } else {
                ICON_CHEVRON_DOWN
            };
            let (ic, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            paint_icon(ui, ic.center(), chevron, 13.0, FAINT);
            ui.add_space(4.0);
            ui.label(RichText::new(cat.group_title()).small().family(bold()).color(MUTED));
            ui.add_space(6.0);
            ui.label(RichText::new(count.to_string()).small().color(FAINT));
        },
    );
    resp.clicked()
}

fn sidebar_section_header(ui: &mut egui::Ui, title: &str, open: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        *open = !*open;
    }
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(12.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.label(RichText::new(title).small().color(FAINT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let chev = if *open {
                    ICON_CHEVRON_DOWN
                } else {
                    ICON_CHEVRON_RIGHT
                };
                let (ic, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                paint_icon(ui, ic.center(), chev, 12.0, FAINT);
            });
        },
    );
    *open
}

fn sidebar_item(
    ui: &mut egui::Ui,
    label: &str,
    count: Option<usize>,
    icon: char,
    color: Color32,
    active: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let pill = rect.shrink2(vec2(8.0, 1.0));
    if active {
        ui.painter().rect_filled(pill, RADIUS, SURFACE);
    } else if resp.hovered() {
        ui.painter().rect_filled(pill, RADIUS, HOVER);
    }

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(pill.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            let (ic, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            paint_icon(ui, ic.center(), icon, 13.5, if active { TEXT } else { color });
            ui.add_space(4.0);
            ui.label(
                RichText::new(label)
                    .size(12.5)
                    .color(if active { TEXT } else { MUTED }),
            );
            if let Some(c) = count {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(c.to_string()).small().color(FAINT));
                });
            }
        },
    );
    resp.clicked()
}

fn tab_pill(ui: &mut egui::Ui, text: &str, active: bool) -> Response {
    let (bg, fg, border) = if active {
        (SURFACE, TEXT, BORDER)
    } else {
        (Color32::TRANSPARENT, MUTED, Color32::TRANSPARENT)
    };
    btn(ui, text, (bg, fg, border), (HOVER, TEXT, border))
}

fn filter_chip(ui: &mut egui::Ui, text: &str, active: bool) -> Response {
    let (bg, fg, border) = if active {
        (SURFACE, TEXT, BORDER)
    } else {
        (Color32::TRANSPARENT, MUTED, BORDER.gamma_multiply(0.5))
    };
    btn(ui, text, (bg, fg, border), (HOVER, TEXT, BORDER))
}

fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(4)
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).family(bold()).color(fg));
        });
}

enum PanelIcon {
    Sidebar,
    Inspector,
}

fn icon_toggle_btn(ui: &mut egui::Ui, icon: PanelIcon, active: bool, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip);
    if active {
        ui.painter().rect_filled(rect, RADIUS, SURFACE);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, RADIUS, HOVER);
    }
    let ch = match icon {
        PanelIcon::Sidebar => ICON_PANEL_LEFT,
        PanelIcon::Inspector => ICON_PANEL_RIGHT,
    };
    let color = if active || resp.hovered() { TEXT } else { MUTED };
    paint_icon(ui, rect.center(), ch, 15.0, color);
    resp.clicked()
}

enum RailGlyph {
    Ports,
    Group,
    Memory,
    Refresh,
}

fn rail_icon(ui: &mut egui::Ui, glyph: RailGlyph, active: bool, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip);
    if active {
        ui.painter().rect_filled(rect, RADIUS, SURFACE);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, RADIUS, HOVER);
    }
    let ch = match glyph {
        RailGlyph::Ports => ICON_LAYERS,
        RailGlyph::Group => ICON_LAYOUT_GRID,
        RailGlyph::Memory => ICON_ACTIVITY,
        RailGlyph::Refresh => ICON_REFRESH,
    };
    let color = if active || resp.hovered() { TEXT } else { MUTED };
    paint_icon(ui, rect.center(), ch, 15.5, color);
    resp.clicked()
}

enum Glyph {
    Minimize,
    Maximize,
    Close,
}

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
    let ch = match glyph {
        Glyph::Minimize => ICON_MINUS,
        Glyph::Maximize => ICON_SQUARE,
        Glyph::Close => ICON_X,
    };
    let size = match glyph {
        Glyph::Maximize => 12.0,
        _ => 14.0,
    };
    paint_icon(ui, rect.center(), ch, size, if hovered { TEXT } else { MUTED });
    resp.clicked()
}

/// Resize handles along the edges of the frameless window.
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

/// Split a row into [port, process, kind, memory, pid, action] column rects.
fn columns(row: Rect) -> [Rect; 6] {
    let r = row.shrink2(vec2(PAD, 0.0));
    let process_w = (r.width() - PORT_W - KIND_W - MEM_W - PID_W - ACTION_W).max(80.0);
    let mut x = r.left();
    let mut take = |w: f32| {
        let col = Rect::from_x_y_ranges(x..=x + w, r.y_range());
        x += w;
        col
    };
    [
        take(PORT_W),
        take(process_w),
        take(KIND_W),
        take(MEM_W),
        take(PID_W),
        take(ACTION_W),
    ]
}

fn format_bytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else {
        format!("{mb:.1} MB")
    }
}

fn cell(ui: &mut egui::Ui, rect: Rect, text: RichText) {
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| ui.add(Label::new(text).truncate()),
    );
}

fn status_bar(ui: &mut egui::Ui, visible: usize, total: usize) {
    let rect = ui.max_rect();
    ui.painter()
        .hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, BORDER));
    let inner = rect.shrink2(vec2(PAD, 0.0));
    let ports = if total == 1 { "port" } else { "ports" };
    let msg = if visible == total {
        format!("{total} listening {ports}  ·  your processes only")
    } else {
        format!("{visible} of {total} listening {ports}  ·  filtered")
    };
    ui.painter().text(
        Pos2::new(inner.left(), inner.center().y),
        Align2::LEFT_CENTER,
        msg,
        FontId::proportional(11.5),
        FAINT,
    );
}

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

type Look = (Color32, Color32, Color32);

fn btn_primary(ui: &mut egui::Ui, text: &str) -> Response {
    let none = Color32::TRANSPARENT;
    btn(
        ui,
        text,
        (ACCENT, Color32::WHITE, none),
        (ACCENT_HOVER, Color32::WHITE, none),
    )
}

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
        ui.add(
            Button::new(RichText::new(text).size(12.0).family(bold()))
                .min_size(vec2(0.0, 24.0)),
        )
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

fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let proportional = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(bold(), proportional);

    for (name, bytes, family) in [
        (
            "inter-regular",
            include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice(),
            FontFamily::Proportional,
        ),
        (
            "inter-semibold",
            include_bytes!("../assets/fonts/Inter-SemiBold.ttf").as_slice(),
            bold(),
        ),
        (
            "lucide",
            include_bytes!("../assets/fonts/lucide.ttf").as_slice(),
            icons(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.to_string());
    }

    if let Some(bytes) = system_font("monospace") {
        fonts
            .font_data
            .insert("monospace".to_string(), Arc::new(FontData::from_owned(bytes)));
        if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
            list.insert(0, "monospace".to_string());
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

/// Renders the window off-screen to `target/screenshots/*.png`.
/// Run with: `cargo test -- --ignored screenshots`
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
            .with_size([1080.0, 660.0])
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        setup(harness.state_mut());
        harness.run_steps(4);
        let image = harness.render().expect("render failed");
        std::fs::create_dir_all("target/screenshots").unwrap();
        image
            .save(format!("target/screenshots/{name}.png"))
            .unwrap();
    }

    #[test]
    fn kill_button_opens_confirm_dialog() {
        let mut harness = egui_kittest::Harness::builder()
            .with_size([1080.0, 660.0])
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        harness.state_mut().listeners = Ok(parse_ss(SAMPLE));
        harness.run_steps(2);
        assert!(harness.state().confirm_kill.is_none());

        // With grouping enabled, the first group is Web & Runtimes and first row is node on 3000.
        harness.get_all_by_label("Kill").next().unwrap().click();
        harness.run_steps(2);

        assert_eq!(
            harness.state().confirm_kill.as_ref().map(|c| (c.0, c.1)),
            Some((48213, 3000))
        );
        harness.get_by_label("Kill process");
        harness.get_by_label("Cancel").click();
        harness.run_steps(2);
        assert!(harness.state().confirm_kill.is_none());
    }

    #[test]
    #[ignore = "renders PNGs; run explicitly"]
    fn screenshots() {
        shot("main", |app| {
            let mut list = parse_ss(SAMPLE);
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
