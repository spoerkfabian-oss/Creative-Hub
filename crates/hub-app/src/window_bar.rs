//! The window's own frame: minimize, full size and close buttons, moving the window at its
//! top row and changing its size at its edges. The system draws none of this for a window
//! without decorations.
//!
//! The buttons are three plain shapes (a bar, a frame, a square) with a gradient from the upper
//! left to the lower right: soft at rest, full under the mouse. Taken over from Musiton
//! (`musiton-ui/src/window_bar.rs`); all apps of the suite get the same ones.

use egui::{
    pos2, vec2, Color32, CursorIcon, Mesh, Painter, PointerButton, Pos2, Rect, ResizeDirection,
    Response, Sense, Ui, ViewportCommand,
};

use crate::language::tr;
use crate::look;

/// Width of a button.
const BUTTON: f32 = 42.0;
/// Size of its picture (a multiple of 4, so that its parts lie on whole points).
const ICON: f32 = 16.0;
/// How close to the window's edge the mouse changes its size.
const EDGE: f32 = 5.0;
/// The same along an edge from a corner.
const CORNER: f32 = 14.0;

/// What a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Minimize,
    /// Full size, or back.
    Maximize,
    Close,
}

impl Button {
    /// The gradient's two colours, upper left and lower right: soft at rest (a little deeper on
    /// a light row, where they would fade away), full under the mouse.
    fn colors(self, hovered: bool, dark: bool) -> (Color32, Color32) {
        let rgb = Color32::from_rgb;
        let (full, soft) = match self {
            Self::Minimize => (
                (rgb(255, 228, 92), rgb(255, 61, 139)),
                (rgb(255, 243, 168), rgb(255, 122, 176)),
            ),
            Self::Maximize => (
                (rgb(47, 243, 224), rgb(122, 44, 255)),
                (rgb(157, 255, 245), rgb(168, 120, 255)),
            ),
            Self::Close => (
                (rgb(255, 176, 46), rgb(224, 0, 45)),
                (rgb(255, 212, 138), rgb(255, 74, 102)),
            ),
        };
        let between = |a: Color32, b: Color32| a.lerp_to_gamma(b, 0.5);
        match (hovered, dark) {
            (true, _) => full,
            (false, true) => soft,
            (false, false) => (between(soft.0, full.0), between(soft.1, full.1)),
        }
    }

    /// Its picture inside `r`: rectangles without overlaps.
    fn shape(self, r: Rect) -> Vec<Rect> {
        let q = r.width() / 4.0;
        let part = |x0: f32, y0: f32, x1: f32, y1: f32| {
            Rect::from_min_max(r.min + vec2(x0, y0) * q, r.min + vec2(x1, y1) * q)
        };
        match self {
            Self::Minimize => vec![part(0.0, 3.0, 4.0, 4.0)],
            Self::Maximize => vec![
                part(0.0, 0.0, 4.0, 1.0),
                part(0.0, 1.0, 1.0, 3.0),
                part(3.0, 1.0, 4.0, 3.0),
                part(0.0, 3.0, 4.0, 4.0),
            ],
            Self::Close => vec![r],
        }
    }
}

/// Fills `parts` of `whole` with one gradient that runs over all of `whole`.
fn gradient(painter: &Painter, whole: Rect, parts: &[Rect], (from, to): (Color32, Color32)) {
    let color = |p: Pos2| {
        let along = (p - whole.min) / whole.size();
        from.lerp_to_gamma(to, ((along.x + along.y) / 2.0).clamp(0.0, 1.0))
    };
    let mut mesh = Mesh::default();
    for r in parts {
        let first = mesh.vertices.len() as u32;
        for p in [
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
        ] {
            mesh.colored_vertex(p, color(p));
        }
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    }
    painter.add(mesh);
}

fn button(ui: &mut Ui, rect: Rect, kind: Button, name: &str) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(("window", name)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    let hovered = resp.hovered() || resp.has_focus();
    if hovered {
        let shade = look::mark(ui.visuals().dark_mode, 18);
        ui.painter().rect_filled(rect, 0.0, shade);
    }
    let corner = (rect.center() - vec2(ICON, ICON) / 2.0).round();
    let icon = Rect::from_min_size(corner, vec2(ICON, ICON));
    let colors = kind.colors(hovered, ui.visuals().dark_mode);
    let parts = kind.shape(icon);
    let whole = parts.iter().copied().reduce(|a, b| a.union(b));
    gradient(ui.painter(), whole.unwrap_or(icon), &parts, colors);
    resp.on_hover_text(name)
}

fn is_maximized(ui: &Ui) -> bool {
    ui.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// Lets the system move or resize the window with the pressed mouse. It keeps the release of
/// the button for itself, so egui would think it still down and ignore the next press.
fn hand_over(ctx: &egui::Context, command: ViewportCommand) {
    ctx.send_viewport_cmd(command);
    ctx.stop_dragging();
    ctx.input_mut(|i| i.pointer = egui::PointerState::default());
}

/// Makes `row` the window's top row: the buttons lie at its right end, dragging it moves the
/// window, a double-click makes it full size and back. Returns what is left of the row. Call it
/// before drawing on the row, so that what is drawn there gets the clicks.
pub fn top_row(ui: &mut Ui, row: Rect) -> Rect {
    let maximized = is_maximized(ui);
    let id = ui.scope_id().with("window row");
    let drag = ui.interact(row, id, Sense::click_and_drag());
    let ctx = ui.ctx().clone();
    if drag.double_clicked_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if drag.drag_started_by(PointerButton::Primary) {
        hand_over(&ctx, ViewportCommand::StartDrag);
    }
    let split = row.right() - 3.0 * BUTTON;

    let full = if maximized { "Restore" } else { "Maximize" };
    let buttons = [
        (
            Button::Minimize,
            "Minimize",
            ViewportCommand::Minimized(true),
        ),
        (
            Button::Maximize,
            full,
            ViewportCommand::Maximized(!maximized),
        ),
        (Button::Close, "Close window", ViewportCommand::Close),
    ];
    for (i, (kind, name, command)) in buttons.into_iter().enumerate() {
        let left = split + i as f32 * BUTTON;
        let rect = Rect::from_min_size(pos2(left, row.top()), vec2(BUTTON, row.height()));
        if button(ui, rect, kind, &tr(name)).clicked() {
            ctx.send_viewport_cmd(command);
        }
    }
    row.with_max_x(split)
}

/// The parts of a window `r` where its size can be changed. Corners come last: they lie on
/// top of the edges.
fn edges(r: Rect) -> [(ResizeDirection, CursorIcon, Rect); 8] {
    use ResizeDirection as D;
    let (min, max) = (r.min, r.max);
    let zone = |x0, y0, x1, y1| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    let corner = |x: f32, y: f32| {
        Rect::from_center_size(pos2(x, y), vec2(CORNER, CORNER) * 2.0).intersect(r)
    };
    [
        (
            D::North,
            CursorIcon::ResizeNorth,
            zone(min.x, min.y, max.x, min.y + EDGE / 2.0),
        ),
        (
            D::South,
            CursorIcon::ResizeSouth,
            zone(min.x, max.y - EDGE, max.x, max.y),
        ),
        (
            D::West,
            CursorIcon::ResizeWest,
            zone(min.x, min.y, min.x + EDGE, max.y),
        ),
        (
            D::East,
            CursorIcon::ResizeEast,
            zone(max.x - EDGE, min.y, max.x, max.y),
        ),
        (
            D::NorthWest,
            CursorIcon::ResizeNorthWest,
            corner(min.x, min.y),
        ),
        (
            D::NorthEast,
            CursorIcon::ResizeNorthEast,
            corner(max.x, min.y),
        ),
        (
            D::SouthWest,
            CursorIcon::ResizeSouthWest,
            corner(min.x, max.y),
        ),
        (
            D::SouthEast,
            CursorIcon::ResizeSouthEast,
            corner(max.x, max.y),
        ),
    ]
}

/// Lets the mouse change the window's size at its edges and draws a thin line around it.
/// Call it after everything else: the edges lie on top.
pub fn frame(ui: &mut Ui) {
    if is_maximized(ui) || ui.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
        return;
    }
    let window = ui.ctx().content_rect();
    let near = |p: Pos2| !window.shrink(EDGE).contains(p);
    // Corners only reach as far inwards as the edges do: the rest belongs to the content.
    if ui.input(|i| i.pointer.latest_pos().is_some_and(near)) {
        for (i, (direction, cursor, zone)) in edges(window).into_iter().enumerate() {
            let id = ui.scope_id().with(("window edge", i));
            let resp = ui.interact(zone, id, Sense::drag()).on_hover_cursor(cursor);
            if resp.drag_started_by(PointerButton::Primary) {
                hand_over(ui.ctx(), ViewportCommand::BeginResize(direction));
            }
        }
    }
    let line = ui.visuals().window_stroke;
    ui.painter()
        .rect_stroke(window, 0.0, line, egui::StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    use super::*;

    /// Whether the window was asked for `command` during the last frame.
    fn asked(harness: &Harness<'_>, command: &ViewportCommand) -> bool {
        let mut windows = harness.output().viewport_output.values();
        windows.any(|w| w.commands.contains(command))
    }

    #[test]
    fn every_button_does_what_it_says() {
        for (name, command) in [
            ("Minimize", ViewportCommand::Minimized(true)),
            ("Maximize", ViewportCommand::Maximized(true)),
            ("Close window", ViewportCommand::Close),
        ] {
            let mut harness = Harness::new_ui(|ui| {
                let row = ui.max_rect().with_max_y(ui.max_rect().top() + 34.0);
                top_row(ui, row);
                frame(ui);
            });
            harness.get_by_label(name).click();
            let mut found = false;
            for _ in 0..4 {
                harness.step();
                found |= asked(&harness, &command);
            }
            assert!(found, "{name}");
        }
    }

    #[test]
    fn pictures_stay_inside_and_do_not_overlap() {
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(ICON, ICON));
        for (kind, share) in [
            (Button::Minimize, 0.25),
            (Button::Maximize, 0.75),
            (Button::Close, 1.0),
        ] {
            let parts = kind.shape(r);
            assert!(parts.iter().all(|p| r.contains_rect(*p)));
            let area: f32 = parts.iter().map(|p| p.area()).sum();
            assert_eq!(area, share * r.area(), "{kind:?}");
        }
    }
}
