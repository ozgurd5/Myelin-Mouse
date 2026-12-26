//! The pages of the window, one file for each. Each lays itself out from the model with the controls of
//! `controls/ui.rs` and tells the worker what a person wants; everything else is the frame's.

#[cfg(feature = "recorded")]
mod all;
pub mod also;
mod buttons;
mod device;
mod lighting;
mod overview;
mod performance;
mod power;
#[cfg(feature = "recorded")]
pub mod trial;

use crate::frame::Screen;

/// What stands in the place of Overview: only builds made for tests have more than one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum First {
    #[default]
    Overview,
    #[cfg(feature = "recorded")]
    Trial,
    #[cfg(feature = "recorded")]
    Controls,
}

pub fn all(first: First) -> Vec<Box<dyn Screen>> {
    let first: Box<dyn Screen> = match first {
        First::Overview => Box::<overview::Overview>::default(),
        #[cfg(feature = "recorded")]
        First::Trial => Box::<trial::Trial>::default(),
        #[cfg(feature = "recorded")]
        First::Controls => Box::<all::All>::default(),
    };
    vec![
        first,
        Box::<performance::Performance>::default(),
        Box::<buttons::Buttons>::default(),
        Box::<lighting::Lighting>::default(),
        Box::<power::Power>::default(),
        Box::<device::Device>::default(),
    ]
}
