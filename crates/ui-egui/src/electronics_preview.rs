//! Host presentation for the local PCBcraft workspace experiment.
use egui::{Rect, Ui};

#[derive(Clone, Copy)]
pub enum Action {
    ToggleDock,
    Move,
    Rotate,
    Undo,
    Redo,
    Flip,
    Drag,
    Measure,
    Connected,
    Wire,
    Label,
    Text,
    Mirror,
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
    pub menu: Option<usize>,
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

use crate::{
    ribbon,
    ui_kit::{self, BackingTooltipExt as _},
};
use solidcraft_ui_text::tr_label;

/// Use the same tab strip, search position and fold behavior as the Model workspace.
pub(crate) fn ribbon(app: &mut crate::SolveApp, ui: &mut Ui, rect: Rect, folded: bool, floating: bool) -> Option<bool> {
    let search = !crate::toolbar::search_in_header(app);
    let width = if search { ui_kit::CommandSearch::closed_width(ui.ctx(), crate::keymap::display_for(app, "ui.palette").as_deref()) } else { 0.0 };
    let accent = solidcraft_theme::TabAccent::current(ui.ctx());
    let preview = app.electronics_preview.as_ref()?;
    let (dock_id, dock_label) = if preview.undocked { ("dock", tr!("ui.electronics.dock")) } else { ("undock", tr!("ui.electronics.undock")) };
    let tabs = ribbon::Tabs {
        tabs: [("pcb", tr!("ui.electronics.layout")), ("schematic", tr!("ui.electronics.schematic"))]
            .into_iter()
            .map(|(id, label)| ribbon::Tab { id, label, accent, contextual: false, aliases: &[] })
            .collect(),
        active: if preview.schematic { "schematic" } else { "pcb" },
        add: None,
        menu_open_from: &|_| false,
        search_width: width,
        buttons: preview.movable.then_some(ribbon::TabButton { id: dock_id, label: dock_label, ready: Ok(()) }).into_iter().collect(),
        floating,
        underline: None,
        handles: ribbon::TabHandles { tab: "electronics:", tab_rect: "toolbar_tab:electronics:", add: "", action: "electronics:" },
    };
    let top = Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.top() + ribbon::TAB_ROW_HEIGHT));
    let out = ribbon::tabs(ui, &tabs, top);
    if search {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("sc_ribbon_search"), out.search));
    }
    let mut clicked = None;
    for action in out.actions {
        match action {
            ribbon::TabAction::Select { index, already } => {
                let state = app.electronics_preview.as_mut()?;
                state.schematic = index == 1;
                state.menu = None;
                clicked = Some(already);
                ui.ctx().request_repaint();
            }
            ribbon::TabAction::Run { .. } => {
                let state = app.electronics_preview.as_mut()?;
                state.menu = None;
                state.action = Some(Action::ToggleDock);
            }
            ribbon::TabAction::Menu { at } => crate::context_menu::open_for(app, at, crate::context_menu::Target::Toolbar),
            ribbon::TabAction::Add { .. } => {}
        }
    }
    let state = app.electronics_preview.as_mut()?;
    if folded || state.undocked {
        state.menu = None;
    } else {
        groups(state, ui, Rect::from_min_max(top.left_bottom(), rect.max), app.preferences.ribbon_labels, app.preferences.ribbon_small_icons);
    }
    clicked
}

type Tool = (Action, &'static str, &'static str, &'static str);

/// Keep menu picks, visible buttons and automation handles on the same action table.
fn groups(state: &mut State, ui: &mut Ui, rect: Rect, labels: bool, small_icons: bool) {
    let mut groups: Vec<(&str, &str, Vec<Tool>)> = Vec::new();
    if state.schematic {
        groups.push((
            "electronics-connect",
            tr!("ui.electronics.connect"),
            vec![
                (Action::Wire, tr!("ui.electronics.wire"), "electronics:wire", "line"),
                (Action::Label, tr!("ui.electronics.label"), "electronics:label", "drawing_leader"),
                (Action::Text, tr_label("Text"), "electronics:text", "text"),
            ],
        ));
    }
    let side = if state.schematic {
        (Action::Mirror, tr!("ui.electronics.mirror"), "electronics:mirror", "sketch_mirror")
    } else {
        (Action::Flip, tr!("ui.electronics.flip"), "electronics:flip", "mirror")
    };
    groups.push((
        "electronics-modify",
        tr_label("Modify"),
        vec![
            (Action::Move, tr_label("Move"), "electronics:move", "move"),
            (Action::Rotate, tr_label("Rotate"), "electronics:rotate", "rotate_member"),
            side,
        ],
    ));
    if !state.schematic {
        groups.push((
            "electronics-route",
            tr!("ui.electronics.route"),
            vec![
                (Action::Route, tr!("ui.electronics.track"), "electronics:route", "pcb_track"),
                (Action::Via, tr!("ui.electronics.via"), "electronics:via", "pcb_via"),
                (Action::Drag, tr!("ui.electronics.drag"), "electronics:drag", "drag_joint"),
            ],
        ));
        if state.dimensions {
            groups.push((
                "electronics-dimension",
                tr_label("Dimension"),
                vec![
                    (Action::ReferenceDimension, tr!("ui.electronics.reference"), "electronics:dimension", "drawing_dimension"),
                    (Action::DrivingDimension, tr!("ui.electronics.driving"), "electronics:driving-dimension", "dimension"),
                ],
            ));
        }
        groups.push((
            "electronics-inspect",
            tr_label("Inspect"),
            vec![
                (Action::Measure, tr_label("Measure"), "electronics:measure", "measure"),
                (Action::Connected, tr!("ui.electronics.connected"), "electronics:connected", "select_components"),
            ],
        ));
    }
    let open = state.menu;
    let row = ribbon::Row {
        groups: groups
            .iter()
            .enumerate()
            .map(|(index, (key, name, entries))| ribbon::Group {
                key,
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
                        size: if labels {
                            ribbon::ButtonSize { width: ribbon::button_width(ui.painter(), label), min_width: ribbon::BUTTON_MIN_WIDTH }
                        } else {
                            ribbon::ButtonSize { width: 40.0, min_width: 40.0 }
                        },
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
                icon: entries.first().map(|entry| entry.3),
                enabled: true,
                open: open == Some(index),
                running: None,
                more: entries.iter().map(|(_, label, id, icon)| ui_kit::Item::action(id, label, icon)).collect(),
            })
            .collect(),
        labels,
        small_icons,
        accent: solidcraft_theme::TabAccent::current(ui.ctx()),
        exit: false,
        reveal: None,
        more_tip: tr_label("More toolbar panels"),
        handles: crate::toolbar::RIBBON_HANDLES,
    };
    let output = ribbon::show(ui, &row, rect, &mut |_| None);
    let run = |id: &str| groups.iter().flat_map(|(_, _, tools)| tools).find(|t| t.2 == id).map(|t| t.0);
    for drawn in &output.buttons {
        if let Some((_, label, id, _)) = groups.get(drawn.group).and_then(|(_, _, entries)| entries.get(drawn.index)) {
            solidcraft_ui_registry::publish_handle(id, drawn.response.rect.center());
            let _ = drawn.response.clone().backing_on_hover_text(*label);
        }
    }
    for picked in output.menu_picked {
        state.action = run(&picked.id);
    }
    for action in output.actions {
        match action {
            ribbon::Action::Run { id, .. } => state.action = run(&id),
            ribbon::Action::Section { group } | ribbon::Action::Open { group } => state.menu = (open != Some(group)).then_some(group),
            ribbon::Action::Menu { .. } | ribbon::Action::Drop { .. } => {}
        }
    }
    let Some(index) = state.menu else { return };
    let Some(drawn) = output.groups.iter().find(|drawn| drawn.group == index) else {
        state.menu = None;
        return;
    };
    let Some(group) = row.groups.get(index) else {
        state.menu = None;
        return;
    };
    let menu = ui_kit::Menu::popup(
        ui.ctx(),
        ui.scope_id().with(("electronics-group", index)),
        ui_kit::MenuAnchor::Rect(drawn.label),
        &group.more,
        open != Some(index),
    );
    if let Some(picked) = menu.picked {
        state.action = run(&picked.id);
    }
    if menu.close {
        state.menu = None;
    }
}
