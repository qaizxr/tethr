use gpui::TaskExt;
use gpui::{
    App, Bounds, Div, Entity, FontWeight, QuitMode, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, rgb, size,
};
use gpui_platform::application;
use tethr::components::{self as ui, InputAppearance, Select, SelectOption, TextInput, Variant};
use tethr::theme::{self, Palette};

fn main() {
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            tethr::init(cx);
            let bounds = Bounds::centered(None, size(px(866.), px(468.)), cx);
            cx.open_window(
                WindowOptions {
                    titlebar: Some(gpui::TitlebarOptions {
                        appears_transparent: cfg!(windows),
                        ..Default::default()
                    }),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(790.), px(420.))),
                    ..Default::default()
                },
                |window, cx| {
                    window.set_window_title("Tethr · Components");
                    cx.new(Gallery::new)
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}

struct Gallery {
    name: Entity<TextInput>,
    category: Entity<Select>,
    checked: bool,
    enabled: bool,
    active: usize,
    percent: u8,
    last: &'static str,
    tab: usize,
}
impl Gallery {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            name: cx.new(|cx| TextInput::new("Enter a name", InputAppearance::Boxed, cx)),
            category: cx.new(|cx| {
                Select::new(
                    "category",
                    vec![
                        SelectOption::new("Personal"),
                        SelectOption::new("Work"),
                        SelectOption::new("Shared"),
                    ],
                    0,
                    cx,
                )
            }),
            checked: true,
            enabled: false,
            active: 1,
            percent: 50,
            last: "Ready",
            tab: 0,
        }
    }
}
fn row() -> Div {
    div().flex().items_center().gap_2()
}
fn group(title: &'static str) -> Div {
    div().flex().flex_col().gap(px(16.)).child(label(title))
}
fn stack(p: Palette) -> Div {
    ui::panel(p).gap(px(16.)).p(px(20.))
}
fn label(text: &'static str) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(16.))
        .font_weight(FontWeight(530.))
        .child(text)
}
impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::current(cx);
        let mut buttons = row().flex_wrap();
        for (name, variant) in [
            ("Primary", Variant::Primary),
            ("Secondary", Variant::Secondary),
            ("Ghost", Variant::Ghost),
            ("Danger", Variant::Danger),
        ] {
            buttons = buttons.child(ui::button(name, name, variant, ui::Size::Md, p).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.last = name;
                    cx.notify();
                }),
            ));
        }
        let mut choices = ui::segmented(p).debug_selector(|| "segments".into());
        for (idx, name) in ["Small", "Medium", "Large"].into_iter().enumerate() {
            choices = choices.child(
                ui::segment(("size", idx), name, self.active == idx, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.active = idx;
                        cx.notify();
                    },
                )),
            );
        }
        let left = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(
                group("Buttons").child(
                    stack(p).child(buttons).child(
                        row()
                            .child(ui::button_disabled(
                                "disabled",
                                "Disabled",
                                Variant::Secondary,
                                ui::Size::Md,
                                p,
                            ))
                            .child(div().flex_1())
                            .child(ui::badge(self.last, p)),
                    ),
                ),
            )
            .child(
                group("Fields").child(
                    stack(p)
                        .gap(px(20.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(label("Text input"))
                                .child(self.name.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(label("Dropdown"))
                                .child(self.category.clone()),
                        ),
                ),
            );
        let right = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(
                group("Selection controls").child(
                    ui::panel(p)
                        .px(px(20.))
                        .child(
                            ui::checkbox(
                                "check",
                                "Remember choice",
                                "Keep the current selection",
                                self.checked,
                                p,
                            )
                            .py(px(20.))
                            .debug_selector(|| "check".into())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.checked = !this.checked;
                                cx.notify()
                            })),
                        )
                        .child(
                            ui::switch(
                                "switch",
                                "Notifications",
                                "Show desktop alerts",
                                self.enabled,
                                p,
                            )
                            .py(px(20.))
                            .debug_selector(|| "switch".into())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.enabled = !this.enabled;
                                cx.notify()
                            })),
                        )
                        .child(
                            row()
                                .py(px(20.))
                                .justify_between()
                                .child(label("Size"))
                                .child(choices),
                        ),
                ),
            )
            .child(
                group("Progress").child(
                    stack(p).child(
                        row()
                            .child(ui::badge(format!("{}%", self.percent), p))
                            .child(div().flex_1().child(ui::progress(self.percent, p)))
                            .child(
                                ui::button("step", "Advance", Variant::Secondary, ui::Size::Md, p)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.percent = if this.percent == 100 {
                                            0
                                        } else {
                                            this.percent + 25
                                        };
                                        cx.notify();
                                    })),
                            ),
                    ),
                ),
            );
        // Segmented tabs on the same black-track treatment as the app switchers.
        let mut tab_items = row().gap(px(2.));
        for (i, name) in ["Controls", "Surfaces"].into_iter().enumerate() {
            tab_items = tab_items.child(
                ui::tab(("tab", i), name, self.tab == i, p)
                    .debug_selector(|| name.into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tab = i;
                        cx.notify()
                    })),
            );
        }
        let tabs = div()
            .flex()
            .items_center()
            .ml(px(28.))
            .p(px(3.))
            .rounded(px(9.))
            .bg(rgb(p.seg_track()))
            .child(tab_items);
        let body = if self.tab == 0 {
            div().flex().gap(px(32.)).child(left).child(right)
        } else {
            ui::panel(p)
                .child(
                    ui::toolbar()
                        .child("Toolbar")
                        .child(div().flex_1())
                        .child(ui::badge("Badge", p)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .p(px(20.))
                        .gap(px(16.))
                        .child("Panel")
                        .child(ui::raised(p).child("Raised surface")),
                )
        };
        ui::root(p)
            .flex()
            .flex_col()
            .child(ui::title_bar(tabs, div(), 44., p))
            .child(
                div()
                    .id("preview")
                    .flex_1()
                    .overflow_y_scroll()
                    .px(px(40.))
                    .py(px(24.))
                    .child(body),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Focusable;
    #[gpui::test]
    fn field_geometry_is_stable_on_focus(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| Gallery::new(cx));
        cx.run_until_parked();
        let input = view.read_with(cx, |g, _| g.name.clone());
        let field = cx.debug_bounds("boxed-input").unwrap();
        let select = cx.debug_bounds("category").unwrap();
        assert_eq!(field.size.height, px(32.));
        assert_eq!(
            field.right() - cx.debug_bounds("input-value").unwrap().right(),
            px(12.)
        );
        assert_eq!(select.size, field.size);
        assert_eq!(select.left(), field.left());
        assert_eq!(
            cx.debug_bounds("segments").unwrap().size,
            size(px(232.), px(28.))
        );
        let value = cx.debug_bounds("input-value").unwrap();
        assert_eq!(value.left() - field.left(), px(12.));
        assert_eq!(
            cx.debug_bounds("category-value").unwrap().left(),
            value.left()
        );
        cx.update(|window, cx| window.focus(&input.focus_handle(cx), cx));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("input-value").unwrap(), value);
    }

    #[gpui::test]
    fn dropdown_opens_above_the_field_near_the_bottom(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = cx.add_window_view(|_, cx| Gallery::new(cx));
        let handle = cx.update(|window, _| window.window_handle());
        cx.simulate_window_resize(handle, size(px(866.), px(468.)));
        cx.run_until_parked();
        let field = cx.debug_bounds("category").unwrap();
        cx.simulate_click(field.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        let menu = cx.debug_bounds("category-menu").unwrap();
        assert_eq!(menu.left(), field.left());
        assert_eq!(menu.right(), field.right());
        assert_eq!(field.top() - menu.bottom(), px(4.));
    }

    #[gpui::test]
    fn switching_tabs_keeps_both_targets_in_place(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| Gallery::new(cx));
        cx.run_until_parked();
        let controls = cx.debug_bounds("Controls").unwrap();
        let surfaces = cx.debug_bounds("Surfaces").unwrap();
        assert_eq!(controls.size.height, px(28.));
        assert_eq!(surfaces.left() - controls.right(), px(2.));
        for (target, index) in [(surfaces, 1), (controls, 0)] {
            cx.simulate_click(target.center(), gpui::Modifiers::none());
            cx.run_until_parked();
            assert_eq!(view.read_with(cx, |g, _| g.tab), index);
            assert_eq!(cx.debug_bounds("Controls").unwrap(), controls);
            assert_eq!(cx.debug_bounds("Surfaces").unwrap(), surfaces);
        }
    }

    #[gpui::test]
    fn preview_controls(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| Gallery::new(cx));
        cx.run_until_parked();
        let input = view.read_with(cx, |g, _| g.name.clone());
        cx.update(|window, cx| window.focus(&input.focus_handle(cx), cx));
        cx.simulate_input("Example");
        assert_eq!(
            input.read_with(cx, |field, _| field.text().to_owned()),
            "Example"
        );
        for id in ["check", "switch"] {
            let point = cx.debug_bounds(id).unwrap().center();
            cx.simulate_click(point, gpui::Modifiers::none());
            cx.run_until_parked();
        }
        assert_eq!(
            view.read_with(cx, |g, _| (g.checked, g.enabled)),
            (false, true)
        );
    }
}
