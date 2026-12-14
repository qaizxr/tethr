use crate::app::{Action, Desktop, Page};
use gpui::{Context, ExternalPaths, Focusable, KeyDownEvent, Window};
use tethr::components::InputSubmit;

pub fn handle_submit(this: &mut Desktop, _: &InputSubmit, w: &mut Window, cx: &mut Context<Desktop>) {
    if this.manual.read(cx).focus_handle(cx).is_focused(w) {
        this.act(Action::Manual, w, cx);
    }
}

pub fn handle_key_down(
    this: &mut Desktop,
    e: &KeyDownEvent,
    w: &mut Window,
    cx: &mut Context<Desktop>,
) {
    let modal = this.link.has_modal();
    if e.keystroke.modifiers.control && !modal {
        if e.keystroke.key == "f" {
            let field = match this.page {
                Page::History if !this.prefs.history.is_empty() => &this.history_search,
                Page::Settings => &this.search,
                _ => return,
            };
            this.content_scroll.set_offset(Default::default());
            w.focus(&field.read(cx).focus_handle(cx), cx);
            cx.notify();
            return;
        }
        let home_target = if !this.link.peers().is_empty() {
            Page::Ready
        } else {
            Page::Home
        };
        let page = match e.keystroke.key.as_str() {
            "," => Some(Page::Settings),
            "1" => Some(home_target),
            "2" | "t" => Some(Page::Transfers),
            "3" => Some(Page::Speed),
            "4" | "h" => Some(Page::History),
            _ => None,
        };
        if let Some(page) = page {
            this.act(Action::Page(page), w, cx);
            return;
        }
    }
    match e.keystroke.key.as_str() {
        "tab" if e.keystroke.modifiers.shift => w.focus_prev(cx),
        "tab" => w.focus_next(cx),
        "escape" if this.open_menu.is_some() => {
            this.open_menu = None;
            cx.notify();
        }
        "escape"
            if !modal
                && this.page == Page::History
                && !this.history_search.read(cx).text().is_empty() =>
        {
            this.act(Action::ClearSearch, w, cx)
        }
        "escape"
            if (this.connection_help.is_some() || !this.message.is_empty()) && !modal =>
        {
            this.act(Action::Dismiss, w, cx)
        }
        "escape" if !modal => {
            this.act(Action::Back, w, cx)
        }
        _ => {}
    }
}

pub fn handle_drop(
    this: &mut Desktop,
    files: &ExternalPaths,
    _: &mut Window,
    cx: &mut Context<Desktop>,
) {
    this.add_paths(files.paths().to_vec());
    cx.notify();
}
