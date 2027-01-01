//! The demo, in the window: what it starts with, how to get into it, and a reminder that it isn't real.
use super::*;

/// The made-up company has two repos and a model with a few ready answers.
pub(super) fn settings() -> Keep { use cloud::{ask::{Ai, Maker}, repos::Repo}; Keep { tenant: "contoso".into(), repos: ["https://github.com/contoso/platform", "https://dev.azure.com/contoso/Cloud%20Team/_git/payroll"].iter().filter_map(|r| Repo::parse(r).ok()).collect(), propose: true, ai: Ai { on: true, maker: Maker::Other, place: "https://contoso.example".into(), model: "Sample answers".into(), ..Default::default() }, ..Default::default() } }
/// Starts a copy of its own, next to this one.
fn start(w: &mut Window, cx: &mut App) { let r = std::env::current_exe().and_then(|me| std::process::Command::new(me).arg("--demo").spawn()); match r { Ok(_) => cloud::logs::noted("Opened the demo", "", "Done"), Err(e) => w.push_notification(Notification::error(format!("The demo couldn't be opened: {e}")), cx) } }
pub(super) fn offer(id: &'static str) -> Option<Button> { if cloud::demo::on() { return None; } Some(Button::new(id).small().ghost().icon(IconName::Eye).label("Look around with made-up data").tooltip("Opens a demo in a window of its own. It doesn't need Azure, and can't reach it.").on_click(|_, w, cx| start(w, cx))) }
impl RuneCloud {
    pub(super) fn demo_chip(&self) -> Option<Div> { cloud::demo::on().then(|| h_flex().flex_shrink_0().h(px(24.)).px(px(10.)).rounded_full().bg(hue(EMBER, 0.16)).border_1().border_color(hue(EMBER, 0.6)).text_size(px(12.)).child("Demo")) }
    pub(super) fn demo_box(&self) -> Option<Div> { cloud::demo::on().then(|| pane().border_color(hue(EMBER, 0.4)).flex().items_center().gap(px(14.)).child(v_flex().flex_1().min_w_0().child(title("Contoso isn't real")).child(quiet("Everything here is made up. Try anything you like: nothing leaves this PC, and it's all gone when you open the demo again."))).child(Button::new("demo-end").small().secondary().label("Close the demo").on_click(|_, _, cx| cx.quit()))) }
}
