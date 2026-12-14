//! Dropdown/select component.
//!
//! Renders a boxed (or compact ghost) trigger showing the current value.
//! Clicking opens a floating menu (via `deferred`/`anchored`, the same
//! pattern as GPUI's popover example) with a high-layer fill (no border
//! or drop shadow) and a check next to the selected option.
//!
//! Interactions:
//! - Click trigger to toggle. The trigger lives inside the same wrapper
//!   that listens for `on_mouse_down_out`, so a click on the trigger never
//!   counts as an "outside" click, while a click anywhere else closes.
//! - Options select on mouse-down and stop propagation.
//! - With the menu open the select takes keyboard focus: Up/Down move the
//!   highlight, Enter confirms, Escape closes.
//!
//! Observe this entity from the parent to react to value changes.

use gpui::{
    Anchor, App, Bounds, Context, Div, FocusHandle, Focusable, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, PathBuilder, Pixels, Render, SharedString,
    Stateful, Styled, Window, actions, anchored, canvas, deferred, div, point, prelude::*, px, rgb,
};

use crate::theme;

actions!(
    select,
    [SelectNext, SelectPrevious, SelectConfirm, SelectCancel]
);

#[derive(Clone)]
pub struct SelectOption {
    pub label: SharedString,
}

impl SelectOption {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

pub struct Select {
    focus_handle: FocusHandle,
    id: SharedString,
    options: Vec<SelectOption>,
    selected: usize,
    highlighted: usize,
    open: bool,
    disabled: bool,
    trigger_bounds: Bounds<Pixels>,
}

impl Select {
    pub fn new(
        id: impl Into<SharedString>,
        options: Vec<SelectOption>,
        selected: usize,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            id: id.into(),
            options,
            selected,
            highlighted: selected,
            open: false,
            disabled: false,
            trigger_bounds: Bounds::default(),
        }
    }

    pub fn selected_label(&self) -> Option<&str> {
        self.options.get(self.selected).map(|o| o.label.as_ref())
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.open = open;
        if open {
            self.highlighted = self.selected;
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index;
        self.highlighted = index;
        self.open = false;
        cx.notify();
    }

    fn on_trigger_mouse_down(
        &mut self,
        _event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.disabled {
            self.set_open(!self.open, window, cx);
            cx.stop_propagation();
        }
    }

    fn on_mouse_down_out(
        &mut self,
        _event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open {
            self.open = false;
            cx.notify();
        }
    }

    fn on_option_mouse_down(
        &mut self,
        index: usize,
        _event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choose(index, cx);
        cx.stop_propagation();
    }

    fn on_option_mouse_move(
        &mut self,
        index: usize,
        _event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.highlighted != index {
            self.highlighted = index;
            cx.notify();
        }
    }

    fn next(&mut self, _: &SelectNext, _window: &mut Window, cx: &mut Context<Self>) {
        if self.open && !self.options.is_empty() {
            self.highlighted = (self.highlighted + 1) % self.options.len();
            cx.notify();
        }
    }

    fn previous(&mut self, _: &SelectPrevious, _window: &mut Window, cx: &mut Context<Self>) {
        if self.open && !self.options.is_empty() {
            self.highlighted = if self.highlighted == 0 {
                self.options.len() - 1
            } else {
                self.highlighted - 1
            };
            cx.notify();
        }
    }

    fn confirm(&mut self, _: &SelectConfirm, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if self.open {
            let index = self.highlighted;
            self.choose(index, cx);
        } else {
            // Enter on a focused, closed select opens it (keyboard flow:
            // Tab to the field, Enter to open, arrows + Enter to choose).
            self.set_open(true, window, cx);
        }
        cx.stop_propagation();
    }

    fn cancel(&mut self, _: &SelectCancel, _window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.highlighted = self.selected;
            cx.notify();
            cx.stop_propagation();
        }
    }

    fn render_menu(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = theme::current(cx);
        let mut menu = div()
            .debug_selector(|| format!("{}-menu", self.id))
            .id(SharedString::from(format!("{}-menu", self.id)))
            .flex()
            .flex_col()
            .gap(px(2.))
            .p_1()
            .max_h(px(240.))
            .overflow_y_scroll()
            .rounded(px(6.))
            .bg(rgb(p.layer_hi))
            .text_size(px(13.));

        for (index, option) in self.options.iter().enumerate() {
            let is_selected = index == self.selected;
            let is_highlighted = index == self.highlighted;

            let mut row = div()
                .debug_selector(|| format!("{}-option-{index}", self.id))
                .id(format!("{}-option-{index}", self.id))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .h(px(theme::FIELD_HEIGHT))
                .pl(px(theme::FIELD_INSET - 4.))
                .pr(px(8.))
                .rounded(px(4.))
                .cursor_pointer()
                .text_color(rgb(p.text))
                .font_weight(gpui::FontWeight(440.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev, window, cx| {
                        this.on_option_mouse_down(index, ev, window, cx)
                    }),
                )
                .on_mouse_move(cx.listener(move |this, ev, window, cx| {
                    this.on_option_mouse_move(index, ev, window, cx)
                }));

            if is_highlighted {
                row = row.bg(p.hover_fill());
            }

            row = row.child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(option.label.clone()),
            );

            menu = menu.child(
                row.child(
                    div()
                        .flex_shrink_0()
                        .size(px(16.))
                        .text_center()
                        .line_height(px(16.))
                        .text_color(rgb(p.icon))
                        .child(if is_selected { "✓" } else { "" }),
                ),
            );
        }

        menu
    }
}

fn chevron(open: bool, size: f32, color: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let y = px(if open { -2. } else { 2. });
            let mut path = PathBuilder::stroke(px(1.4));
            path.move_to(center + point(px(-4.), -y));
            path.line_to(center + point(px(0.), y));
            path.line_to(center + point(px(4.), -y));
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
    .size(px(size))
    .flex_shrink_0()
}

impl Render for Select {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(_window);
        let selected_label = self.selected_label().unwrap_or("").to_owned();

        let trigger_id = self.id.clone();
        // The popup is deferred, so measure the actual trigger before opening
        // and reposition it if the parent scrolls or resizes while open.
        let entity = cx.entity();
        let measure = canvas(
            move |bounds, _, cx| {
                entity.update(cx, |this, cx| {
                    if this.trigger_bounds != bounds {
                        this.trigger_bounds = bounds;
                        if this.open {
                            cx.notify();
                        }
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let p = theme::current(cx);
        let mut root = div()
            .debug_selector(|| trigger_id.to_string())
            .id(trigger_id)
            .child(measure)
            .flex()
            .key_context("Select")
            .when(!self.disabled, |s| s.track_focus(&self.focus_handle(cx)))
            .on_action(cx.listener(Self::next))
            .on_action(cx.listener(Self::previous))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::cancel))
            .on_mouse_down_out(cx.listener(Self::on_mouse_down_out))
            .text_size(px(13.))
            .h(px(theme::FIELD_HEIGHT))
            .w_full()
            .pl(px(theme::FIELD_INSET))
            .pr(px(8.))
            .items_center()
            .justify_between()
            .gap_2()
            .rounded(px(6.))
            .when(focused && !self.open, |s| {
                s.child(theme::focus_ring_radius(rgb(p.focus).into(), 6.))
            })
            .bg(rgb(if self.open { p.field_hover } else { p.field }))
            .font_weight(gpui::FontWeight(440.))
            .text_color(rgb(p.text));

        if !self.disabled {
            root = root
                .cursor_pointer()
                .when(!self.open, |s| s.hover(move |s| s.bg(rgb(p.field_hover))))
                .on_mouse_down(MouseButton::Left, cx.listener(Self::on_trigger_mouse_down));
        } else {
            root = root.opacity(0.5);
        }

        root = root
            .line_height(px(16.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .debug_selector(|| format!("{}-value", self.id))
                    .child(SharedString::from(selected_label)),
            )
            .child(chevron(self.open, 20., p.text_muted));

        if self.open {
            let width = self.trigger_bounds.size.width;
            root = root.child(deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .attach(self.trigger_bounds, Anchor::BottomLeft)
                    .offset(point(px(0.), px(4.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.render_menu(cx).w(width)),
            ));
        }

        root
    }
}

impl Focusable for Select {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{KeyBinding, Modifiers, TestAppContext, point};

    #[gpui::test]
    fn dropdown_opens_toggles_and_selects(cx: &mut TestAppContext) {
        let (select, cx) = cx.add_window_view(|_, cx| {
            Select::new(
                "test-select",
                vec![
                    SelectOption::new("Alpha"),
                    SelectOption::new("Beta"),
                    SelectOption::new("Gamma"),
                ],
                0,
                cx,
            )
        });

        cx.update(|_, cx| {
            cx.bind_keys([
                KeyBinding::new("down", SelectNext, Some("Select")),
                KeyBinding::new("up", SelectPrevious, Some("Select")),
                KeyBinding::new("enter", SelectConfirm, Some("Select")),
                KeyBinding::new("escape", SelectCancel, Some("Select")),
            ])
        });
        cx.run_until_parked();

        let trigger = point(px(10.), px(10.));
        let outside = point(px(500.), px(500.));

        // Open via trigger, navigate with the keyboard, confirm with Enter.
        cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::none());
        assert!(select.read_with(cx, |s, _| s.is_open()));
        cx.simulate_keystrokes("down");
        assert_eq!(select.read_with(cx, |s, _| s.highlighted), 1);
        cx.simulate_keystrokes("enter");
        assert_eq!(select.read_with(cx, |s, _| s.selected), 1);
        assert!(!select.read_with(cx, |s, _| s.is_open()));

        // Select by the rendered row bounds so the test also checks menu spacing.
        cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::none());
        assert!(select.read_with(cx, |s, _| s.is_open()));
        cx.run_until_parked();
        let field = cx.debug_bounds("test-select").unwrap();
        let menu = cx.debug_bounds("test-select-menu").unwrap();
        assert_eq!(menu.size.width, field.size.width);
        assert_eq!(menu.top() - field.bottom(), px(4.));
        let second = cx.debug_bounds("test-select-option-1").unwrap();
        let third = cx.debug_bounds("test-select-option-2").unwrap();
        assert_eq!(third.size.height, px(32.));
        assert_eq!(third.top() - second.bottom(), px(2.));
        cx.simulate_mouse_down(third.center(), MouseButton::Left, Modifiers::none());
        assert_eq!(select.read_with(cx, |s, _| s.selected), 2);
        assert!(!select.read_with(cx, |s, _| s.is_open()));

        // Clicking the trigger again toggles the menu closed.
        cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::none());
        assert!(select.read_with(cx, |s, _| s.is_open()));
        cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::none());
        assert!(!select.read_with(cx, |s, _| s.is_open()));

        // Clicking outside closes the menu.
        cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::none());
        assert!(select.read_with(cx, |s, _| s.is_open()));
        cx.simulate_mouse_down(outside, MouseButton::Left, Modifiers::none());
        assert!(!select.read_with(cx, |s, _| s.is_open()));

        // Escape closes without changing the selection.
        cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::none());
        cx.simulate_keystrokes("down");
        cx.simulate_keystrokes("escape");
        assert!(!select.read_with(cx, |s, _| s.is_open()));
        assert_eq!(select.read_with(cx, |s, _| s.selected), 2);

        // Enter on the focused, closed select opens it (keyboard flow).
        // Highlight starts at the selection (2); Down wraps to 0.
        cx.simulate_keystrokes("enter");
        assert!(select.read_with(cx, |s, _| s.is_open()));
        cx.simulate_keystrokes("down");
        cx.simulate_keystrokes("enter");
        assert_eq!(select.read_with(cx, |s, _| s.selected), 0);
        assert!(!select.read_with(cx, |s, _| s.is_open()));
    }
}
