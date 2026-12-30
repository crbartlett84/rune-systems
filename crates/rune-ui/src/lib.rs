//! The Rune Systems look. Every Rune app starts here; see DESIGN.md.
use gpui_kit::assets::{Assets, IconName, icon_assets};
use gpui_kit::component::{Icon, Theme, ThemeConfig, ThemeMode, tooltip::Tooltip, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::rc::Rc;

/// Neon orange: something here is open, waiting or asking for attention.
pub const EMBER: u32 = 0xff7a1a;
/// Neon blue: something here is moving, chosen or live.
pub const VOLT: u32 = 0x1f9dff;
pub const TEXT: u32 = 0xf1f4fb;
pub const MUTED: u32 = 0x98a2b8;
pub const FAINT: u32 = 0x667089;
pub const NEW: u32 = 0x38e08b;
pub const CHANGED: u32 = 0xffd23f;
pub const GONE: u32 = 0xff4d63;

icon_assets!(ExtraIcons, [CirclePlay, Server, Undo2, Flame, BrickWall, BrickWallFire, ArrowRight, SquareTerminal, Truck, Activity, AppWindow, ArrowDownLeft, ArrowUpRight, Waypoints, EthernetPort, ClockFading, Pause, Play, FolderOpen, Copy, Search, ShieldAlert, ShieldCheck, TriangleAlert, Download, Trash, Unplug, CircleX, X, ArrowDown, ArrowUp, Globe, IdCard, Funnel, FileText, FilePlus, Clock, ChevronUp, ChevronDown, ArrowDownToLine, Crosshair, FolderPlus, KeyRound, Lock, Monitor, Plus, Save, ListTree, FileKey, Link, Cpu, Gauge, Cog, Power, FileSearch, ChevronRight, ChevronLeft, House, LayoutDashboard, MessageCircle, Settings, Send, Timer, Utensils, Calendar, Paperclip, Repeat, Sun, Moon, Cloud, CloudFog, CloudRain, CloudSnow, CloudLightning, CloudSun, Check, ExternalLink, LogOut, Users, CloudOff, EyeOff, Eye, FileCheck, Boxes, RefreshCw, CircleQuestionMark, Layers, ClipboardCopy, ListChecks, Coins, Sparkles, Bell]);
/// The icons a Rune app carries: the component set plus ours.
pub struct RuneAssets;
impl AssetSource for RuneAssets {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> { match ExtraIcons.load(path)? { Some(f) => Ok(Some(f)), None => Assets.load(path) } }
    fn list(&self, path: &str) -> Result<Vec<SharedString>> { let mut v = ExtraIcons.list(path)?; v.extend(Assets.list(path)?); v.sort(); v.dedup(); Ok(v) }
}

pub fn hue(c: u32, alpha: f32) -> Hsla { let mut h: Hsla = rgb(c).into(); h.a = alpha; h }
pub fn sheen(alpha: f32) -> Hsla { hue(0xffffff, alpha) }

pub const MONO: &str = "Cascadia Mono";

/// Call once, after `gpui_kit::init`.
pub fn apply(cx: &mut App) {
    let mut config: ThemeConfig = serde_json::from_str(include_str!("theme.json")).expect("the built-in theme is valid");
    let fonts = cx.text_system().all_font_names();
    let has = |n: &str| fonts.iter().any(|f| f == n);
    config.font_family = Some(if has("Segoe UI Variable") { "Segoe UI Variable" } else { "Segoe UI" }.into());
    config.mono_font_family = Some(if has(MONO) { MONO } else { "Consolas" }.into());
    let config = Rc::new(config);
    Theme::global_mut(cx).apply_config(&config);
    Theme::change(ThemeMode::Dark, None, cx);
}

/// Dark glass shows what is behind the window, softened. Needs translucent surfaces.
pub fn window_options(title: &str, cx: &mut App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1320.), px(820.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(1040.), px(600.))),
        window_background: WindowBackgroundAppearance::Blurred,
        titlebar: Some(TitlebarOptions { title: Some(title.to_string().into()), ..gpui_kit::component::TitleBar::title_bar_options() }),
        ..gpui_kit::component::TitleBar::window_options()
    }
}

fn shadow(c: Hsla, x: f32, y: f32, blur: f32, spread: f32, inset: bool) -> BoxShadow { BoxShadow { color: c, offset: point(px(x), px(y)), blur_radius: px(blur), spread_radius: px(spread), inset } }

/// A pane of glass: lighter at the top, a bright top edge, a soft drop.
pub fn glass() -> Div {
    div().rounded(px(14.)).border_1().border_color(sheen(0.13))
        .bg(linear_gradient(180., linear_color_stop(sheen(0.105), 0.), linear_color_stop(sheen(0.035), 1.)))
        .shadow(vec![shadow(sheen(0.16), 0., 1., 0., 0., true), shadow(hue(0x000000, 0.35), 0., 10., 28., -8., false)])
}

/// The neon around something that is on. Use on one thing at a time.
pub fn glow(c: u32, strength: f32) -> Vec<BoxShadow> { vec![shadow(hue(c, 0.55 * strength), 0., 0., 12., 0., false), shadow(hue(c, 0.25 * strength), 0., 0., 34., 2., false)] }

/// Two far-off lights behind the glass, blue from the top right and orange from
/// the bottom left, so the panes have something to catch.
pub fn ambient() -> impl IntoElement {
    let wash = |angle: f32, c: u32, a: f32, reach: f32| div().absolute().inset_0().bg(linear_gradient(angle, linear_color_stop(hue(c, a), 0.), linear_color_stop(hue(c, 0.), reach)));
    div().absolute().inset_0().overflow_hidden().child(wash(225., VOLT, 0.26, 0.55)).child(wash(45., EMBER, 0.20, 0.42))
}

fn stroke(w: &mut Window, width: f32, c: Hsla, pts: &[Point<Pixels>]) {
    let mut p = PathBuilder::stroke(px(width));
    p.move_to(pts[0]);
    for q in &pts[1..] { p.line_to(*q); }
    if let Ok(path) = p.build() { w.paint_path(path, c); }
}
/// One neon line: a wide faint pass under a thin bright one.
fn neon(w: &mut Window, c: u32, pts: &[Point<Pixels>]) { stroke(w, 6., hue(c, 0.16), pts); stroke(w, 3.2, hue(c, 0.28), pts); stroke(w, 1.6, hue(c, 1.), pts); }

/// Each app is named for a rune, cut in the same three colours.
#[derive(Clone, Copy, PartialEq)]
pub enum Rune {
    /// F, wealth that moves: RuneFlow.
    Fehu,
    /// R, the journey: RuneTrail.
    Raidho,
    /// Protection: RuneVault.
    Algiz,
    /// P, what fate holds: RunePulse.
    Perthro,
    /// B, birth and home: RuneHearth.
    Berkano,
    /// T, the sky: RuneCloud.
    Tiwaz,
}
/// The family mark: an upright stave with one branch in each colour. Runes were
/// cut, so every line is straight.
pub fn mark(rune: Rune, side: f32) -> impl IntoElement {
    canvas(|_, _, _| {}, move |b, _, w, _| {
        let at = |x: f32, y: f32| point(b.origin.x + px(x * side), b.origin.y + px(y * side));
        let k = side / 24.;
        let cuts = match rune {
            Rune::Fehu => [(EMBER, vec![at(0.36, 0.20), at(0.80, 0.42)]), (VOLT, vec![at(0.36, 0.52), at(0.80, 0.74)]), (TEXT, vec![at(0.36, 0.06), at(0.36, 0.94)])],
            Rune::Perthro => [(EMBER, vec![at(0.28, 0.10), at(0.52, 0.35), at(0.80, 0.09)]), (VOLT, vec![at(0.28, 0.90), at(0.52, 0.65), at(0.80, 0.91)]), (TEXT, vec![at(0.28, 0.06), at(0.28, 0.94)])],
            Rune::Berkano => [(EMBER, vec![at(0.34, 0.12), at(0.72, 0.31), at(0.34, 0.50)]), (VOLT, vec![at(0.34, 0.50), at(0.72, 0.69), at(0.34, 0.88)]), (TEXT, vec![at(0.34, 0.06), at(0.34, 0.94)])],
            Rune::Tiwaz => [(EMBER, vec![at(0.50, 0.10), at(0.16, 0.44)]), (VOLT, vec![at(0.50, 0.10), at(0.84, 0.44)]), (TEXT, vec![at(0.50, 0.06), at(0.50, 0.94)])],
            Rune::Algiz => [(EMBER, vec![at(0.50, 0.56), at(0.14, 0.12)]), (VOLT, vec![at(0.50, 0.56), at(0.86, 0.12)]), (TEXT, vec![at(0.50, 0.06), at(0.50, 0.94)])],
            Rune::Raidho => [(VOLT, vec![at(0.36, 0.52), at(0.78, 0.92)]), (EMBER, vec![at(0.32, 0.10), at(0.74, 0.31), at(0.32, 0.52)]), (TEXT, vec![at(0.32, 0.06), at(0.32, 0.94)])],
        };
        for (c, pts) in cuts {
            if c != TEXT { for (wide, a) in [(7.5, 0.05), (6., 0.07), (4.8, 0.09), (3.8, 0.12)] { stroke(w, wide * k, hue(c, a), &pts); } }
            stroke(w, 2.6 * k, hue(c, 1.), &pts);
        }
    }).size(px(side)).flex_shrink_0()
}

/// Where a branch sits on its stave.
#[derive(Clone, Copy, PartialEq)]
pub enum Twig { Middle, Last }
/// The stave beside one row of a list: the upright runs past, and a branch comes off to the row.
pub fn twig(c: u32, kind: Twig, height: f32) -> impl IntoElement {
    canvas(|_, _, _| {}, move |b, _, w, _| {
        let at = |x: f32, y: f32| point(b.origin.x + px(x), b.origin.y + px(y));
        let mid = height / 2.;
        stroke(w, 1.4, sheen(0.24), &[at(7., 0.), at(7., if kind == Twig::Last { mid - 7. } else { height })]);
        neon(w, c, &[at(7., mid - 7.), at(18., mid)]);
    }).w(px(24.)).h(px(height)).flex_shrink_0()
}

/// A small live graph of two series, newest on the right.
pub fn graph(a: Vec<u64>, b: Vec<u64>, slots: usize) -> impl IntoElement {
    canvas(|_, _, _| {}, move |area, _, w, _| {
        let top = a.iter().chain(&b).copied().max().unwrap_or(0).max(2048) as f32;
        let (wd, ht) = (f32::from(area.size.width), f32::from(area.size.height) - 4.);
        for (series, c) in [(&b, EMBER), (&a, VOLT)] {
            if series.len() < 2 { continue; }
            let from = slots.saturating_sub(series.len());
            let pts: Vec<_> = series.iter().enumerate().map(|(i, v)| point(area.origin.x + px((from + i) as f32 * wd / (slots - 1) as f32), area.origin.y + px(2. + ht * (1. - *v as f32 / top)))).collect();
            let mut fill = PathBuilder::fill();
            let floor = area.origin.y + area.size.height;
            fill.move_to(point(pts[0].x, floor));
            for p in &pts { fill.line_to(*p); }
            fill.line_to(point(pts[pts.len() - 1].x, floor));
            fill.close();
            if let Ok(p) = fill.build() { w.paint_path(p, linear_gradient(180., linear_color_stop(hue(c, 0.26), 0.), linear_color_stop(hue(c, 0.), 1.))); }
            neon(w, c, &pts);
        }
    }).size_full()
}

/// A place on the left rail.
pub fn rail_button(id: &'static str, icon: IconName, label: &'static str, on: bool, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> impl IntoElement { rail_button_at(58., id, icon, label, on, click) }
/// The same, for a rail with a lot in it.
pub fn rail_button_at(tall: f32, id: &'static str, icon: IconName, label: &'static str, on: bool, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> impl IntoElement {
    v_flex().id(id).role(Role::Button).aria_label(label).test_support().relative().w(px(68.)).h(px(tall)).items_center().justify_center().gap(px(if tall < 52. { 2. } else { 5. })).rounded(px(12.)).cursor_pointer()
        .text_size(px(11.)).text_color(if on { hue(TEXT, 1.) } else { hue(MUTED, 1.) })
        .when(on, |d| d.bg(linear_gradient(90., linear_color_stop(hue(VOLT, 0.30), 0.), linear_color_stop(hue(VOLT, 0.06), 1.))).border_1().border_color(hue(VOLT, 0.35)).child(div().absolute().left(px(-9.)).top(px((tall - 28.) / 2.)).w(px(3.)).h(px(26.)).rounded_full().bg(hue(VOLT, 1.)).shadow(glow(VOLT, 1.))))
        .when(!on, |d| d.hover(|s| s.bg(sheen(0.06)).text_color(hue(TEXT, 1.))))
        .child(Icon::new(icon).size(px(20.)).text_color(if on { hue(VOLT, 1.) } else { hue(MUTED, 1.) }))
        .child(label).on_click(click)
}

/// A filter that is on or off.
pub fn chip(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool, c: u32, tip: &'static str, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> impl IntoElement {
    let label: SharedString = label.into();
    div().id(id).role(Role::Button).aria_label(label.clone()).test_support().h(px(28.)).px(px(12.)).flex().items_center().rounded_full().border_1().text_size(px(12.5)).cursor_pointer()
        .map(|d| if on { d.border_color(hue(c, 0.75)).bg(hue(c, 0.16)).text_color(hue(TEXT, 1.)).shadow(glow(c, 0.35)) } else { d.border_color(sheen(0.11)).text_color(hue(MUTED, 1.)).hover(|s| s.bg(sheen(0.06)).text_color(hue(TEXT, 1.))) })
        .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx)).child(label).on_click(click)
}

/// A small coloured word, for a state.
pub fn tag(label: impl Into<SharedString>, c: u32) -> impl IntoElement {
    div().h(px(20.)).px(px(8.)).flex().flex_shrink_0().items_center().rounded_full().text_size(px(11.5)).bg(hue(c, 0.15)).text_color(hue(c, 1.)).child(label.into())
}

/// One fact: a quiet label and its value.
pub fn fact(label: &'static str, value: impl IntoElement) -> impl IntoElement {
    h_flex().items_start().gap(px(12.)).text_size(px(13.)).child(div().w(px(92.)).flex_shrink_0().text_color(hue(MUTED, 1.)).child(label)).child(div().flex_1().min_w_0().child(value))
}
