//! The shared features. Each file knows one feature for the "razer-90" protocol: its commands, its encoding and its
//! limits.

pub mod buttons;
pub mod identity;
pub mod lighting;
pub mod power;
pub mod report_rate;
pub mod sensitivity;

use crate::feature::FeatureFactory;

/// The factories `Registry::standard` holds. Identity is not listed: every mouse has it.
pub(crate) fn standard() -> Vec<Box<dyn FeatureFactory>> {
    vec![
        Box::new(sensitivity::Factory),
        Box::new(report_rate::Factory),
        Box::new(buttons::Factory),
        Box::new(lighting::Factory),
        Box::new(power::BatteryFactory),
        Box::new(power::SleepFactory),
        Box::new(power::LowPowerFactory),
    ]
}

#[cfg(test)]
pub(crate) mod fixture {
    //! Answers in the shape the mouse sends them, for each feature's tests.

    use crate::command::Command;
    use crate::error::Result;
    use crate::report::Report;
    use crate::transport::Exchange;

    /// Answers every exchange with the given arguments and records what was asked.
    pub struct Answering {
        pub answers: Vec<(Command, Vec<u8>)>,
        pub asked: Vec<(Command, Vec<u8>)>,
    }

    impl Answering {
        pub fn new(answers: &[(Command, &[u8])]) -> Self {
            Self { answers: answers.iter().map(|(c, a)| (*c, a.to_vec())).collect(), asked: Vec::new() }
        }
    }

    impl Exchange for Answering {
        fn exchange(&mut self, command: Command, args: &[u8]) -> Result<Report> {
            self.asked.push((command, args.to_vec()));
            let request = Report::request(0x1F, command, args)?;
            let reply =
                self.answers.iter().find(|(c, _)| c.same_as(command)).map(|(_, a)| a.clone()).unwrap_or_default();
            Ok(Report::answer_to(&request, 0x02, &reply))
        }
    }
}
