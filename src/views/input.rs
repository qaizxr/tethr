use crate::app::{Action, Desktop, Page};
use gpui::{Context, ExternalPaths, Focusable, KeyDownEvent, Window};
use tethr::components::InputSubmit;

pub fn handle_submit(
    this: &mut Desktop,
    _: &InputSubmit,
    w: &mut Window,
    cx: &mut Context<Desktop>,
) {
    if this.manual.read(cx).focus_handle(cx).is_focused(w) {
        this.act(Action::Manual, w, cx);
    } else if this.device.read(cx).focus_handle(cx).is_focused(w)
        || this.port.read(cx).focus_handle(cx).is_focused(w)
    {
        this.edits = None;
        if this.apply_field_edits(cx) {
            this.restart_server_in_place();
        }
        cx.notify();
    }
}

pub fn handle_key_down(
    this: &mut Desktop,
    e: &KeyDownEvent,
    w: &mut Window,
    cx: &mut Context<Desktop>,
) {
    let dialog_open = this.link.has_modal()
        || this.confirm_discard
        || this.open_menu == Some(crate::prefs::MenuId::ClearHistory);
    let blocking =
        this.has_blocking_modal() || this.open_menu == Some(crate::prefs::MenuId::ClearHistory);
    let cmd_or_ctrl = e.keystroke.modifiers.control || e.keystroke.modifiers.platform;
    if cmd_or_ctrl && !blocking {
        match e.keystroke.key.as_str() {
            "f" => {
                let field = match this.page {
                    Page::History if !this.prefs.history.is_empty() => &this.history_search,
                    Page::Settings => &this.search,
                    _ => return,
                };
                this.content_scroll.set_offset(Default::default());
                this.settings_scroll.set_offset(Default::default());
                w.focus(&field.read(cx).focus_handle(cx), cx);
                cx.notify();
                return;
            }
            "," => {
                this.act(Action::Page(Page::Settings), w, cx);
                return;
            }
            "1" => {
                this.act(Action::Page(Page::Home), w, cx);
                return;
            }
            "2" | "t" => {
                this.act(Action::Page(Page::Transfers), w, cx);
                return;
            }
            "3" => {
                this.act(Action::Page(Page::Speed), w, cx);
                return;
            }
            "4" | "h" => {
                this.act(Action::Page(Page::History), w, cx);
                return;
            }
            _ => {}
        }
    }
    match e.keystroke.key.as_str() {
        "tab" => {
            let reverse = e.keystroke.modifiers.shift;
            let step = |w: &mut Window, cx: &mut Context<Desktop>| {
                if reverse {
                    w.focus_prev(cx);
                } else {
                    w.focus_next(cx);
                }
            };
            step(w, cx);
            if dialog_open {
                // Prevent Tab focus from landing on background TextInput controls behind a modal.
                for _ in 0..6 {
                    let on_bg_input = [
                        &this.search,
                        &this.history_search,
                        &this.manual,
                        &this.device,
                        &this.port,
                    ]
                    .iter()
                    .any(|input| input.read(cx).focus_handle(cx).is_focused(w));
                    if !on_bg_input {
                        break;
                    }
                    step(w, cx);
                }
            }
        }
        "escape" => {
            if this.open_menu.is_some() {
                this.open_menu = None;
                w.focus(&this.page_focus, cx);
                cx.notify();
            } else if this.confirm_discard {
                this.act(Action::CancelDiscard, w, cx);
            } else if this.link.has_modal() {
                this.act(Action::Pair(false), w, cx);
            } else if this.direct.is_open() {
                this.act(Action::CancelDirect, w, cx);
            } else if this.page == Page::History && !this.history_search.read(cx).text().is_empty()
            {
                this.act(Action::ClearSearch, w, cx);
            } else if this.connection_help.is_some() || !this.message.is_empty() {
                this.act(Action::Dismiss, w, cx);
            } else if this.page == Page::Devices && this.network_details {
                this.act(Action::ToggleNetwork, w, cx);
            } else if this.page == Page::Settings && !this.search.read(cx).text().is_empty() {
                this.search.update(cx, |input, cx| input.clear(w, cx));
                cx.notify();
            }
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
    if this.has_blocking_modal() || this.open_menu == Some(crate::prefs::MenuId::ClearHistory) {
        return;
    }
    this.add_paths(files.paths().to_vec());
    cx.notify();
}
