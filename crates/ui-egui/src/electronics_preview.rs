//! Host presentation for the local PCBcraft workspace experiment.
use egui::{Rect, Ui};

#[derive(Clone, Copy)]
pub enum Action {
    ToggleDock,
    Move,
    Rotate,
    Undo,
    Redo,
    Top,
    Bottom,
    Route,
    Via,
    ReferenceDimension,
    DrivingDimension,
}

/// The shell publishes the canvas bounds and one user intent to the desktop runner.
#[derive(Default)]
pub struct State {
    pub schematic: bool,
    pub canvas: Option<Canvas>,
    pub action: Option<Action>,
    pub dimensions: bool,
    pub movable: bool,
    pub undocked: bool,
}

/// A guest surface and whether its native view owns input.
pub struct Canvas {
    pub bounds: Rect,
    pub focused: bool,
}

/// Place the single guest in its current view after the native shell has laid it out.
pub(crate) fn place_canvas(app: &mut crate::SolveApp, bounds: Rect, focused: bool) {
    if bounds.is_finite()
        && bounds.is_positive()
        && app.electronics_workspace_available()
        && let Some(preview) = &mut app.electronics_preview
    {
        preview.canvas = Some(Canvas { bounds, focused });
        solidcraft_ui_registry::publish_handle("electronics:canvas", bounds.center());
    }
}

/// Draw the Electronics controls in the native ribbon's content area.
pub(crate) fn ribbon(state: &mut State, ui: &mut Ui, rect: Rect, labels: bool, folded: bool) {
    use crate::{
        ribbon,
        ui_kit::{Button, button},
    };
    let mut row = ui.new_child(egui::UiBuilder::new().id_salt("electronics-tabs").max_rect(rect.shrink(6.0)));
    row.set_clip_rect(ui.clip_rect().intersect(rect));
    row.horizontal(|ui| {
        if state.movable {
            let (label, id) = if state.undocked { ("Dock PCBcraft", "electronics:dock") } else { ("Undock PCBcraft", "electronics:undock") };
            let response = button(ui, solidcraft_ui_text::tr_label(label), Button::Small);
            solidcraft_ui_registry::publish_handle(id, response.rect.center());
            if response.clicked() {
                state.action = Some(Action::ToggleDock);
            }
        }
        if state.undocked {
            return;
        }
        for (schematic, label) in [(false, "PCB Layout"), (true, "Schematic")] {
            let selected = state.schematic == schematic;
            let response = button(ui, solidcraft_ui_text::tr_label(label), if selected { Button::SmallSelected } else { Button::Small });
            solidcraft_ui_registry::publish_handle(if schematic { "electronics:schematic" } else { "electronics:pcb" }, response.rect.center());
            if response.clicked() {
                state.schematic = schematic;
            }
        }
    });
    if folded || state.undocked {
        return;
    }
    let edit = ("Edit", [(Action::Move, "Move", "electronics:move", "move"), (Action::Rotate, "Rotate", "electronics:rotate", "rotate_member")]);
    let tools = if state.dimensions {
        [
            edit,
            ("Route", [(Action::Route, "Route Track", "electronics:route", "line"), (Action::Via, "Place Via", "electronics:via", "hole")]),
            (
                "Measure",
                [
                    (Action::ReferenceDimension, "Dimension", "electronics:dimension", "measure"),
                    (Action::DrivingDimension, "Driving Dimension", "electronics:driving-dimension", "measure"),
                ],
            ),
        ]
    } else {
        [
            edit,
            ("History", [(Action::Undo, "Undo", "electronics:undo", "undo"), (Action::Redo, "Redo", "electronics:redo", "redo")]),
            ("Copper", [(Action::Top, "Top copper", "electronics:top", "plane"), (Action::Bottom, "Bottom copper", "electronics:bottom", "plane")]),
        ]
    };
    let visible = match (state.schematic, state.dimensions) {
        (true, true) => 1,
        (true, false) => 2,
        (false, _) => tools.len(),
    };
    let groups = &tools[..visible];
    let row = ribbon::Row {
        groups: groups
            .iter()
            .map(|(name, entries)| ribbon::Group {
                key: name,
                name,
                label: name,
                tip: name,
                buttons: entries
                    .iter()
                    .map(|(_, label, id, icon)| ribbon::Button {
                        id,
                        run: id,
                        label,
                        name: label,
                        icon,
                        size: ribbon::ButtonSize { width: ribbon::button_width(ui.painter(), label), min_width: ribbon::BUTTON_MIN_WIDTH },
                        planned: false,
                        enabled: true,
                        pressed: false,
                        exit: false,
                        split: None,
                        app_paints: false,
                        covers: &[],
                    })
                    .collect(),
                cells: Vec::new(),
                commands: entries.iter().map(|entry| entry.2).collect(),
                icon: None,
                enabled: true,
                open: false,
                running: None,
                more: entries.iter().map(|(_, label, id, icon)| crate::ui_kit::Item::action(*id, *label, *icon)).collect(),
            })
            .collect(),
        labels,
        small_icons: false,
        accent: solidcraft_theme::TabAccent::current(ui.ctx()),
        exit: false,
        reveal: None,
        more_tip: solidcraft_ui_text::tr_label("More toolbar panels"),
        handles: crate::toolbar::RIBBON_HANDLES,
    };
    let below = Rect::from_min_max(egui::pos2(rect.left(), rect.top() + ribbon::TAB_ROW_HEIGHT), rect.max);
    let output = ribbon::show(ui, &row, below, &mut |_| None);
    for drawn in &output.buttons {
        if let Some((_, _, id, _)) = groups.get(drawn.group).and_then(|(_, entries)| entries.get(drawn.index)) {
            solidcraft_ui_registry::publish_handle(id, drawn.response.rect.center());
        }
    }
    for action in output.actions {
        if let ribbon::Action::Run { id, .. } = action {
            state.action = tools.iter().flat_map(|(_, entries)| entries).find(|entry| entry.2 == id).map(|entry| entry.0);
        }
    }
}
