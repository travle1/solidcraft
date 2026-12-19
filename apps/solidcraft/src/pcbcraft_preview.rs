//! Local PCBcraft guest preview, enabled by an explicit launch path.

use std::{path::PathBuf, process::Command, time::Duration};

use craft_dock::{Host, HostConfig, HostEvent, panel::GuestPanel};
use eframe::{egui_wgpu::RenderState, wgpu};
use solidcraft_ui_egui::electronics_preview::Action;

pub(super) struct Preview {
    launch: Option<PathBuf>,
    host: Option<Host>,
    panel: GuestPanel,
    notice: Option<String>,
    moving: Option<u64>,
    schematic: bool,
}

impl Preview {
    /// Read the explicit executable path from the local preview launcher.
    pub(super) fn configured() -> Option<Self> {
        let launch = std::env::var_os("SOLIDCRAFT_PCBCRAFT_PREVIEW").map(PathBuf::from)?;
        Some(Self { launch: Some(launch), host: None, panel: GuestPanel::default(), notice: None, moving: None, schematic: false })
    }

    /// Drain the session even when the user switches to a mechanical tab.
    pub(super) fn poll(&mut self, state: &mut solidcraft_ui_egui::electronics_preview::State) {
        if let Some(host) = &mut self.host {
            for event in host.poll() {
                match event {
                    // The Dock session already requested the return when the user closed the window.
                    HostEvent::UndockClosed { docking } => self.moving = docking,
                    HostEvent::UndockWanted { docked: true } if host.is_undocked() => match host.dock() {
                        Ok(req) => self.moving = Some(req),
                        Err(error) => self.notice = Some(error.to_string()),
                    },
                    HostEvent::Undocked { req, result } | HostEvent::Docked { req, result } if self.moving == Some(req) => {
                        self.moving = None;
                        if let Err(error) = result {
                            self.notice = Some(error.message);
                        }
                    }
                    HostEvent::Connected { app, .. } => log::info!("Electronics guest connected: {}", app.name),
                    HostEvent::Ran { result: Err(failure), .. } => log::warn!("PCBcraft command: {}", failure.message),
                    HostEvent::Exited(reason) | HostEvent::Warning(reason) => self.notice = Some(reason),
                    _ => {}
                }
            }
            state.movable = self.moving.is_none() && host.movable() && !host.has_exited();
            state.undocked = host.is_undocked();
        }
    }

    /// Keep the editor alive without leaving its input focused while the view is hidden.
    pub(super) fn release_input(&mut self) {
        if let Some(host) = &mut self.host {
            self.panel.focus_input(host, false);
            host.set_shown(false);
        }
    }

    /// Start once on a Vulkan renderer and draw the most recent guest frame. The dock host owns texture retirement.
    pub(super) fn paint(&mut self, ui: &mut egui::Ui, renderer: Option<&RenderState>, schematic: bool, receives_input: bool, action: Option<Action>) {
        let Some(renderer) = renderer.filter(|renderer| renderer.adapter.get_info().backend == wgpu::Backend::Vulkan) else {
            ui.label("PCBcraft preview requires Vulkan.");
            return;
        };
        if let Some(executable) = self.launch.take() {
            let scale = ui.ctx().pixels_per_point();
            let ctx = ui.ctx().clone();
            let config = HostConfig {
                app: craft_dock::session::AppInfo::new("SolidCraft", env!("CARGO_PKG_VERSION")),
                width: (ui.available_width() * scale).max(1.0) as u32,
                height: (ui.available_height() * scale).max(1.0) as u32,
                pixels_per_point: scale,
                dark_mode: ui.visuals().dark_mode,
                tool_sets: view_tools(schematic),
            };
            let command = Command::new(executable);
            match Host::spawn(command, &renderer.device, &renderer.queue, &renderer.adapter, config, move || ctx.request_repaint()) {
                Ok(host) => {
                    self.host = Some(host);
                    self.schematic = schematic;
                }
                Err(error) => self.notice = Some(error.to_string()),
            }
        }
        if let Some(host) = &mut self.host {
            if !host.has_exited() {
                if schematic != self.schematic {
                    host.session().set_tool_sets(view_tools(schematic));
                    self.schematic = schematic;
                }
                host.set_shown(true);
                if matches!(action, Some(Action::ToggleDock)) && host.movable() {
                    self.panel.focus_input(host, false);
                    let moved = if host.is_undocked() { host.dock() } else { host.undock(None) };
                    match moved {
                        Ok(req) => self.moving = Some(req),
                        Err(error) => self.notice = Some(error.to_string()),
                    }
                    ui.ctx().request_repaint();
                }
                if let Some(message) = self.notice.take() {
                    log::warn!("PCBcraft dock: {message}");
                    ui.label(message);
                }
                if host.is_undocked() {
                    ui.centered_and_justified(|ui| {
                        ui.label("PCBcraft is open in its own window");
                    });
                    return;
                }
                self.panel.show(ui, host, renderer, &[]);
                if !receives_input {
                    self.panel.focus_input(host, false);
                }
                if let Some(action) = action {
                    self.panel.focus_input(host, true);
                    let (key, modifiers) = match action {
                        Action::ToggleDock => return,
                        Action::ReferenceDimension | Action::DrivingDimension => {
                            let name = if matches!(action, Action::DrivingDimension) { "pcb.dimension.driving" } else { "pcb.dimension.reference" };
                            let run = craft_dock::commands::Run {
                                name: name.into(),
                                params: serde_json::json!({}),
                                origin: Some(craft_dock::commands::Origin::Ui),
                                roots: None,
                            };
                            if let Err(error) = host.session().run(run, Some(Duration::from_secs(3))) {
                                log::warn!("PCBcraft command: {error}");
                            }
                            return;
                        }
                        Action::Move => (egui::Key::M, egui::Modifiers::NONE),
                        Action::Rotate => (egui::Key::R, egui::Modifiers::NONE),
                        Action::Undo => (egui::Key::Z, egui::Modifiers::CTRL),
                        Action::Redo => (egui::Key::Z, egui::Modifiers { shift: true, ..egui::Modifiers::CTRL }),
                        Action::Flip => (egui::Key::F, egui::Modifiers::NONE),
                        Action::Drag => (egui::Key::D, egui::Modifiers::NONE),
                        Action::Measure => (egui::Key::M, egui::Modifiers { shift: true, ..egui::Modifiers::CTRL }),
                        Action::Connected => (egui::Key::U, egui::Modifiers::NONE),
                        Action::Wire => (egui::Key::W, egui::Modifiers::NONE),
                        Action::Label => (egui::Key::L, egui::Modifiers::NONE),
                        Action::Text => (egui::Key::T, egui::Modifiers::NONE),
                        Action::Mirror => (egui::Key::X, egui::Modifiers::NONE),
                        Action::Route => (egui::Key::X, egui::Modifiers::NONE),
                        Action::Via => (egui::Key::X, egui::Modifiers { shift: true, ..egui::Modifiers::CTRL }),
                    };
                    let modifiers = egui::Modifiers { command: modifiers.ctrl, ..modifiers };
                    let event = |pressed| egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers };
                    host.send_input(vec![event(true), event(false)], true);
                }
                return;
            }
            self.panel.reset(renderer);
        }
        if let Some(notice) = &self.notice {
            ui.label(notice);
        }
    }
}

/// Select the guest's visible editing tools through the existing tool-set message.
fn view_tools(schematic: bool) -> Vec<String> {
    vec![if schematic { "schematic" } else { "board" }.into()]
}
