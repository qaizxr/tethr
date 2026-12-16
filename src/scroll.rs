use gpui::{
    App, Bounds, CursorStyle, DispatchPhase, Div, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, Hsla, InspectorElementId, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, ScrollHandle, Stateful, Style, Window, div, fill, point,
    prelude::*, px, relative, size,
};
use std::{cell::Cell, rc::Rc};

const MIN_THUMB: f32 = 28.;

#[derive(Clone, Copy)]
struct DragState {
    start_y: f32,
    start_offset: f32,
}

fn thumb(view: f32, overflow: f32) -> f32 {
    (view * view / (view + overflow)).max(MIN_THUMB).min(view)
}

fn seek_offset(bounds: Bounds<Pixels>, y: Pixels, view: f32, overflow: f32) -> Option<f32> {
    if overflow <= 0. || view <= 0. {
        return None;
    }
    let length = thumb(view, overflow);
    let track = view - length;
    if track <= 0. {
        return None;
    }
    let fraction = ((f32::from(y - bounds.top()) - length / 2.) / track).clamp(0., 1.);
    Some(fraction * overflow)
}

struct Scrollbar {
    handle: ScrollHandle,
    color: Hsla,
}

struct ScrollbarPrepaint {
    drag: Rc<Cell<Option<DragState>>>,
    hitbox: Option<Hitbox>,
}

impl Element for Scrollbar {
    type RequestLayoutState = ();
    type PrepaintState = ScrollbarPrepaint;

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Name("tethr-scrollbar".into()))
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        let drag = window.with_element_state(
            global_id.unwrap(),
            |state: Option<Rc<Cell<Option<DragState>>>>, _| {
                let state = state.unwrap_or_else(|| Rc::new(Cell::new(None)));
                (state.clone(), state)
            },
        );
        let overflow = f32::from(self.handle.max_offset().y);
        let view = f32::from(bounds.size.height);
        let hitbox = if overflow > 0. && view > 0. {
            Some(window.insert_hitbox(bounds, HitboxBehavior::Normal))
        } else {
            drag.set(None);
            None
        };
        ScrollbarPrepaint { drag, hitbox }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        let Some(hitbox) = prepaint.hitbox.clone() else {
            return;
        };
        let overflow = f32::from(self.handle.max_offset().y);
        let view = f32::from(bounds.size.height);
        if overflow <= 0. || view <= 0. {
            prepaint.drag.set(None);
            return;
        }

        let length = thumb(view, overflow);
        let track = (view - length).max(0.);
        let current_offset = (-f32::from(self.handle.offset().y)).clamp(0., overflow);
        let top = (current_offset / overflow).clamp(0., 1.) * track;
        let active = prepaint.drag.get().is_some() || hitbox.is_hovered(window);
        let thumb_color = self.color.opacity(if active { 0.8 } else { 0.45 });
        let rect = Bounds::new(
            bounds.origin + point(px(5.), px(top)),
            size(px(4.), px(length)),
        );
        window.paint_quad(fill(rect, thumb_color).corner_radii(px(2.)));
        window.set_cursor_style(CursorStyle::PointingHand, &hitbox);

        let down_handle = self.handle.clone();
        let down_drag = prepaint.drag.clone();
        let down_hitbox = hitbox.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble
                || event.button != MouseButton::Left
                || !down_hitbox.is_hovered(window)
            {
                return;
            }
            cx.stop_propagation();
            let overflow = f32::from(down_handle.max_offset().y);
            let view = f32::from(bounds.size.height);
            if overflow <= 0. || view <= 0. {
                down_drag.set(None);
                return;
            }
            let length = thumb(view, overflow);
            let track = (view - length).max(0.);
            let cur = (-f32::from(down_handle.offset().y)).clamp(0., overflow);
            let cur_top = (cur / overflow).clamp(0., 1.) * track;
            let local_y = f32::from(event.position.y - bounds.top());
            let start_offset = if local_y >= cur_top && local_y <= cur_top + length {
                cur
            } else if let Some(next) = seek_offset(bounds, event.position.y, view, overflow) {
                down_handle.set_offset(point(down_handle.offset().x, px(-next)));
                next
            } else {
                cur
            };
            down_drag.set(Some(DragState {
                start_y: f32::from(event.position.y),
                start_offset,
            }));
            window.refresh();
        });

        let move_handle = self.handle.clone();
        let move_drag = prepaint.drag.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let Some(state) = move_drag.get() else {
                return;
            };
            if !event.dragging() {
                move_drag.set(None);
                window.refresh();
                return;
            }
            let overflow = f32::from(move_handle.max_offset().y);
            let view = f32::from(bounds.size.height);
            if overflow <= 0. || view <= 0. {
                move_drag.set(None);
                return;
            }
            let track = view - thumb(view, overflow);
            if track <= 0. {
                return;
            }
            let delta_y = f32::from(event.position.y) - state.start_y;
            let next = (state.start_offset + delta_y * (overflow / track)).clamp(0., overflow);
            move_handle.set_offset(point(move_handle.offset().x, px(-next)));
            window.refresh();
        });

        let up_drag = prepaint.drag.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _cx| {
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Left
                && up_drag.get().is_some()
            {
                up_drag.set(None);
                window.refresh();
            }
        });
    }
}

pub fn viewport(content: Stateful<Div>, handle: &ScrollHandle, color: Hsla) -> Div {
    // Inset the track from the viewport's top/bottom edges so the thumb
    // never paints over the host panel's rounded corners.
    let bar = div()
        .absolute()
        .right_0()
        .top(px(8.))
        .bottom(px(8.))
        .w(px(12.))
        .child(Scrollbar {
            handle: handle.clone(),
            color,
        });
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
        .child(bar)
}
