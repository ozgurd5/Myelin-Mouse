//! What the icon shows of what the model knows.

use myelin_host::tray_draw::{size_for, Colours, Look, Mark, Shows, Style};
use myelin_host::{Connection, System};

use super::icon;
use crate::model::Model;

/// What the taskbar asks of the icon. Windows tells when it changes, so it is not looked at again before that.
#[derive(Debug, Clone, Copy)]
pub struct Taskbar {
    size: u32,
    colors: Colours,
}

impl Taskbar {
    pub fn now(system: &dyn System) -> Self {
        Self { size: size_at(icon::dpi()), colors: colors(system) }
    }

    /// Windows says that its colors may be others.
    pub fn colors_changed(&mut self, system: &dyn System) {
        self.colors = colors(system);
    }

    /// Windows says that this is the scale now.
    pub fn scaled(&mut self, dpi: u32) {
        self.size = size_at(dpi);
    }
}

fn size_at(dpi: u32) -> u32 {
    size_for(f64::from(dpi) / 96.0)
}

fn colors(system: &dyn System) -> Colours {
    system.high_contrast().map_or_else(|| Colours::on_taskbar(system.taskbar_is_light()), Colours::high_contrast)
}

pub fn look(model: &Model, taskbar: Taskbar, style: Style) -> Look {
    let mark = if model.connection() != Connection::Ready {
        Some(Mark::Unreachable)
    } else if style.low_mark && model.battery_is_low() {
        Some(Mark::Low)
    } else {
        None
    };
    let (battery, stage) = (model.battery(), model.stages().map(|stages| stages.active));
    Look {
        size: taskbar.size,
        shows: known(model.settings().icon_shows, battery.is_some(), stage.is_some()),
        colours: taskbar.colors,
        battery: battery.unwrap_or_default(),
        stage: stage.unwrap_or_default(),
        mark,
    }
}

/// What was not read yet is left out, for a number or a level that nobody read would be a wrong one. When nothing is
/// left the plain mouse stands there. A battery that the mouse does not have is left out the same way: what was chosen
/// stays chosen, for a mouse that has one.
pub fn known(wanted: Shows, battery: bool, stage: bool) -> Shows {
    match wanted {
        Shows::Battery | Shows::Number | Shows::MouseBattery if !battery => Shows::Mouse,
        Shows::Stage if !stage => Shows::Mouse,
        Shows::StageBattery => match (stage, battery) {
            (true, true) => Shows::StageBattery,
            (true, false) => Shows::Stage,
            (false, true) => Shows::Battery,
            (false, false) => Shows::Mouse,
        },
        wanted => wanted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_not_read_is_left_out() {
        for wanted in Shows::ALL {
            assert_eq!(known(wanted, true, true), wanted);
            assert_eq!(known(wanted, false, false), Shows::Mouse);
        }
        let without = |battery, stage| Shows::ALL.map(|wanted| known(wanted, battery, stage));
        use Shows::{Battery, Mouse, MouseBattery, Number, Stage};
        assert_eq!(without(true, false), [Mouse, Battery, Number, MouseBattery, Mouse, Battery]);
        assert_eq!(without(false, true), [Mouse, Mouse, Mouse, Mouse, Stage, Stage]);
    }

    #[test]
    fn the_size_follows_the_scale_of_the_screen() {
        assert_eq!([96, 120, 144, 192].map(size_at), [16, 20, 24, 32]);
    }
}
