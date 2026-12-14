use gpui::{Div, ScrollHandle, Stateful, canvas, div, fill, point, prelude::*, px, rgb, size};

const MIN_THUMB: f32 = 28.;

fn thumb(view: f32, overflow: f32) -> f32 {
    (view * view / (view + overflow)).max(MIN_THUMB).min(view)
}

fn seek(handle: &ScrollHandle, y: gpui::Pixels) {
    let view = f32::from(handle.bounds().size.height);
    let overflow = f32::from(handle.max_offset().y);
    if overflow <= 0. || view <= MIN_THUMB {
        return;
    }
    let length = thumb(view, overflow);
    let track = view - length;
    if track <= 0. {
        return;
    }
    let fraction = ((f32::from(y - handle.bounds().top()) - length / 2.) / track).clamp(0., 1.);
    handle.set_offset(point(handle.offset().x, px(-fraction * overflow)));
}

pub fn viewport(content: Stateful<Div>, handle: &ScrollHandle, color: u32) -> Div {
    let paint = handle.clone();
    let click = handle.clone();
    let drag = handle.clone();
    // Only mount the scrollbar strip when the content actually overflows;
    // otherwise its invisible 12px hit area would swallow clicks meant for
    // whatever is rendered along the right edge.
    let overflowing = f32::from(handle.max_offset().y) > 0.;
    let bar = div()
        .absolute()
        .right_0()
        .top_0()
        .h_full()
        .w(px(12.))
        .cursor_pointer()
        .opacity(0.45)
        .hover(|s| s.opacity(0.8))
        .on_mouse_down(gpui::MouseButton::Left, move |event, w, _| {
            seek(&click, event.position.y);
            w.refresh();
        })
        .on_mouse_move(move |event, w, _| {
            if event.dragging() {
                seek(&drag, event.position.y);
                w.refresh();
            }
        })
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    let overflow = f32::from(paint.max_offset().y);
                    let view = f32::from(bounds.size.height);
                    if overflow <= 0. || view <= 0. {
                        return;
                    }
                    let length = thumb(view, overflow);
                    let top = (-f32::from(paint.offset().y) / overflow).clamp(0., 1.)
                        * (view - length);
                    let rect = gpui::Bounds::new(
                        bounds.origin + point(px(5.), px(top)),
                        size(px(4.), px(length)),
                    );
                    w.paint_quad(fill(rect, rgb(color)).corner_radii(px(2.)));
                },
            )
            .size_full(),
        );
    div()
        .relative()
        .flex()
        .min_h_0()
        .min_w_0()
        .child(
            content
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .track_scroll(handle),
        )
        .when(overflowing, |s| s.child(bar))
}
