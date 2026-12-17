// COSMIC panel applet: Lenovo battery charging mode (conservation / standard) and BIOS graphics mode.
// SPDX-License-Identifier: GPL-3.0-only

use cosmic::{
    Element, Task,
    app::{self, Core},
    applet::{menu_button, padded_control},
    cosmic_theme::Spacing,
    iced::{
        Alignment, Length, Subscription,
        platform_specific::shell::wayland::commands::popup::destroy_popup, time, widget::column,
        widget::row, window::Id,
    },
    surface, theme,
    widget::{divider, icon, text},
};
use std::{fs, path::Path, process::Command, time::Duration};

const ID: &str = "io.github.blume.CosmicExtAppletPowerSwitch";
const BAT: &str = "/sys/class/power_supply/BAT0";
const HELPER: &str = "/usr/local/bin/power-switch-helper";
const IGPU_PCI: &str = "/sys/bus/pci/devices/0000:00:02.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Charge {
    Conservation,
    Standard,
}

impl Charge {
    const ALL: [Charge; 2] = [Charge::Conservation, Charge::Standard];
    fn label(self) -> &'static str {
        match self {
            Charge::Conservation => "Conservation",
            Charge::Standard => "Standard",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Charge::Conservation => "Stops charging around 80% to extend battery life",
            Charge::Standard => "Charges to 100%",
        }
    }
    fn sysfs(self) -> &'static str {
        match self {
            Charge::Conservation => "Long_Life",
            Charge::Standard => "Standard",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Charge::Conservation => "battery-good-charging-symbolic",
            Charge::Standard => "battery-full-charging-symbolic",
        }
    }
    fn read() -> Option<Self> {
        let raw = read(&format!("{BAT}/charge_types"))?;
        let cur = raw
            .split_whitespace()
            .find(|t| t.starts_with('['))
            .map(|t| t.trim_matches(|c| c == '[' || c == ']').to_string())?;
        Charge::ALL.into_iter().find(|c| c.sysfs() == cur)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gpu {
    Hybrid,
    Discrete,
}

impl Gpu {
    const ALL: [Gpu; 2] = [Gpu::Hybrid, Gpu::Discrete];
    fn label(self) -> &'static str {
        match self {
            Gpu::Hybrid => "Hybrid",
            Gpu::Discrete => "Discrete",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Gpu::Hybrid => "Intel graphics for the desktop, NVIDIA on demand",
            Gpu::Discrete => "NVIDIA drives all displays, best performance",
        }
    }
    fn bios(self) -> &'static str {
        match self {
            Gpu::Hybrid => "Dynamic Graphics",
            Gpu::Discrete => "Discrete Graphics",
        }
    }
    /// Mode the machine actually booted with: the Intel iGPU is hidden in discrete mode.
    fn active() -> Self {
        if Path::new(IGPU_PCI).exists() {
            Gpu::Hybrid
        } else {
            Gpu::Discrete
        }
    }
    /// Mode stored in BIOS (applies at next boot).
    fn configured() -> Option<Self> {
        let out = Command::new("sudo")
            .args(["-n", HELPER, "gpu-get"])
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Gpu::ALL.into_iter().find(|g| g.bios() == s)
    }
}

#[derive(Clone, Debug, Default)]
struct State {
    charge: Option<Charge>,
    gpu_active: Option<Gpu>,
    gpu_configured: Option<Gpu>,
    capacity: Option<u32>,
    status: String,
    health: Option<f32>,
    error: Option<String>,
}

impl State {
    fn load(error: Option<String>) -> Self {
        let capacity = read(&format!("{BAT}/capacity")).and_then(|s| s.parse().ok());
        let health = match (
            read(&format!("{BAT}/energy_full")).and_then(|s| s.parse::<f32>().ok()),
            read(&format!("{BAT}/energy_full_design")).and_then(|s| s.parse::<f32>().ok()),
        ) {
            (Some(f), Some(d)) if d > 0.0 => Some(f / d * 100.0),
            _ => None,
        };
        State {
            charge: Charge::read(),
            gpu_active: Some(Gpu::active()),
            gpu_configured: Gpu::configured(),
            capacity,
            status: read(&format!("{BAT}/status")).unwrap_or_default(),
            health,
            error,
        }
    }
}

fn read(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn run(cmd: &str, args: &[&str]) -> Result<(), String> {
    let out = Command::new(cmd).args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { format!("{cmd} failed") } else { err })
    }
}

pub struct Window {
    core: Core,
    popup: Option<Id>,
    state: State,
}

#[derive(Clone, Debug)]
pub enum Message {
    TogglePopup,
    PopupClosed(Id),
    Tick,
    SetCharge(Charge),
    SetGpu(Gpu),
    Surface(surface::Action<Message>),
}

impl cosmic::Application for Window {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: Self::Flags) -> (Self, app::Task<Self::Message>) {
        (
            Window {
                core,
                popup: None,
                state: State::load(None),
            },
            Task::none(),
        )
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        time::every(Duration::from_secs(5)).map(|_| Message::Tick)
    }

    fn update(&mut self, message: Self::Message) -> app::Task<Self::Message> {
        match message {
            Message::TogglePopup => {
                return if let Some(p) = self.popup.take() {
                    destroy_popup(p)
                } else {
                    self.state = State::load(None);
                    cosmic::surface::surface_task(cosmic::surface::action::app_popup(
                        |_| Default::default(),
                        |app: &mut Self| {
                            let new_id = Id::unique();
                            app.popup = Some(new_id);
                            app.core.applet.get_popup_settings(
                                app.core.main_window_id().unwrap(),
                                new_id,
                                None,
                                None,
                                None,
                            )
                        },
                        None,
                    ))
                };
            }
            Message::PopupClosed(id) => {
                if self.popup.as_ref() == Some(&id) {
                    self.popup = None;
                }
            }
            Message::Tick => {
                let err = self.state.error.take();
                self.state = State::load(err);
            }
            Message::SetCharge(c) => {
                let err = run("sudo", &["-n", HELPER, "charge", c.sysfs()]).err();
                self.state = State::load(err);
            }
            Message::SetGpu(g) => {
                let err = run("sudo", &["-n", HELPER, "gpu", g.bios()]).err();
                self.state = State::load(err);
            }
            Message::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Surface(a));
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let name = self
            .state
            .charge
            .map(Charge::icon)
            .unwrap_or("battery-symbolic");
        self.core
            .applet
            .autosize_window(self.core.applet.icon_button(name).on_press(Message::TogglePopup))
            .into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Self::Message> {
        let Spacing {
            space_xxs, space_s, ..
        } = theme::active().cosmic().spacing;
        let st = &self.state;
        let sep = || padded_control(divider::horizontal::default()).padding([space_xxs, space_s]);

        let mut content = column![].padding([8, 0]);

        // Battery summary
        let status = match st.status.as_str() {
            "Not charging" => "Not charging",
            s => s,
        };
        let mut summary = format!(
            "Battery {}%",
            st.capacity.map(|c| c.to_string()).unwrap_or_else(|| "?".into())
        );
        if !status.is_empty() {
            summary.push_str(&format!(" · {status}"));
        }
        if let Some(h) = st.health {
            summary.push_str(&format!(" · Health {h:.0}%"));
        }
        content = content.push(padded_control(
            row![
                icon::from_name("battery-symbolic").size(24).icon(),
                column![text::heading("Power"), text::caption(summary)],
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ));
        content = content.push(sep());

        // Battery charging
        content = content.push(padded_control(text::heading("Charging Mode")));
        for c in Charge::ALL {
            content = content.push(option_row(
                None,
                c.label(),
                c.hint(),
                st.charge == Some(c),
                Message::SetCharge(c),
            ));
        }
        content = content.push(sep());

        // Graphics
        content = content.push(padded_control(text::heading("Graphics Mode")));
        let selected = st.gpu_configured.or(st.gpu_active);
        for g in Gpu::ALL {
            content = content.push(option_row(
                None,
                g.label(),
                g.hint(),
                selected == Some(g),
                Message::SetGpu(g),
            ));
        }
        if let (Some(cfg), Some(act)) = (st.gpu_configured, st.gpu_active) {
            if cfg != act {
                content = content.push(padded_control(text::caption(format!(
                    "Restart to switch to {} graphics",
                    cfg.label()
                ))));
            }
        } else if st.gpu_configured.is_none() {
            content = content.push(padded_control(text::caption(
                "BIOS graphics setting unavailable (helper not installed)",
            )));
        }

        if let Some(err) = &st.error {
            content = content.push(sep());
            content = content.push(padded_control(text::caption(format!("Error: {err}"))));
        }

        self.core.applet.popup_container(content).into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

fn option_row<'a>(
    icon_name: Option<&'static str>,
    label: &'static str,
    hint: &'static str,
    selected: bool,
    msg: Message,
) -> Element<'a, Message> {
    let mut r = row![].spacing(12).align_y(Alignment::Center);
    if let Some(n) = icon_name {
        r = r.push(icon::from_name(n).size(16).icon());
    }
    r = r.push(column![text::body(label), text::caption(hint)].width(Length::Fill));
    if selected {
        r = r.push(icon::from_name("object-select-symbolic").size(16).icon());
    }
    menu_button(r).on_press(msg).into()
}

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<Window>(())
}
