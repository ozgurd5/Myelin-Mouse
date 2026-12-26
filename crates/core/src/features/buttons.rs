//! What each control does: one setting per control, `buttons.<id>`. Only the default layer; the HyperShift layer is
//! not used in Lite and never written.
//!
//! Payload in both directions: `[profile, control, layer, type, length, params…]` at data size 0x0A. Two traps from
//! PROTOCOL.md shape this file:
//! - The mouse reports a length of 1 for keys and media while carrying 2 bytes, so the type decides how many bytes
//!   are read, never the reported length; and a key is always written with length 2 (length 1 sends a modifier and
//!   no key).
//! - An action this build cannot interpret is kept byte for byte and written back exactly as read.

use serde::Deserialize;

use crate::command::Command;
use crate::error::{Error, Result};
use crate::feature::{
    args_of, config, wrong_value, Control, Feature, FeatureFactory, Name, SettingKind, SettingSpec, WritePlan,
};
use crate::mouse::Header;
use crate::report::{be_bytes, be_u16};
use crate::transport::Exchange;
use crate::value::{Action, Value};

pub const READ: Command = Command::new(0x02, 0x8C, 0x0A);
pub const WRITE: Command = Command::new(0x02, 0x0C, 0x0A);
pub const PREFIX: &str = "buttons.";

const LAYER_DEFAULT: u8 = 0x00;
const TYPE_AT: usize = 3;
const PARAMS_AT: usize = 5;
const PARAM_WINDOW: usize = 5;
/// How many times a control is asked for in all when the answers are for another one.
const LEFTOVER_READS: usize = 5;

const TYPE_NOTHING: u8 = 0x00;
const TYPE_MOUSE: u8 = 0x01;
const TYPE_KEY: u8 = 0x02;
const TYPE_MEDIA: u8 = 0x0A;
const TYPE_HYPERSHIFT: u8 = 0x0C;

/// The media and app codes Lite offers, each verified on this mouse (PROTOCOL.md, consumer usage codes).
pub const MEDIA: &[u16] = &[0x00CD, 0x00B5, 0x00B6, 0x00B7, 0x00E9, 0x00EA, 0x00E2, 0x018A, 0x0223, 0x0192, 0x0221];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    profile: u8,
    #[serde(deserialize_with = "crate::feature::parts")]
    controls: Vec<Control>,
    actions: Vec<String>,
}

pub struct Factory;

impl FeatureFactory for Factory {
    fn key(&self) -> &'static str {
        "buttons"
    }

    fn build(&self, table: &toml::Value, _mouse: &Header) -> Result<Box<dyn Feature>> {
        let config: Config = config(table)?;
        let known = ["mouse", "key", "media", "nothing", "hypershift"];
        if let Some(unknown) = config.actions.iter().find(|a| !known.contains(&a.as_str())) {
            return Err(Error::Internal(format!("action {unknown:?} is not one this build knows")));
        }
        Ok(Box::new(Buttons { config }))
    }
}

pub struct Buttons {
    config: Config,
}

impl Buttons {
    fn control(&self, setting: &str) -> Result<&Control> {
        let id = setting.strip_prefix(PREFIX).unwrap_or(setting);
        self.config
            .controls
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| Error::Internal(format!("this mouse has no control {id:?}")))
    }

    fn offers(&self, action: &str) -> bool {
        self.config.actions.iter().any(|a| a == action)
    }

    /// Refuses an action the interface does not offer for this control. What `encode` refuses is left to it.
    fn check_offered(&self, setting: &str, control: &Control, action: &Action) -> Result<()> {
        let offered = match action {
            Action::Unknown { .. } | Action::Scroll => true,
            Action::Nothing => self.offers("nothing"),
            Action::Mouse { .. } => self.offers("mouse"),
            Action::Key { key: 0, .. } => {
                return Err(Error::out_of_range(setting, "a modifier on its own does nothing"));
            }
            Action::Key { .. } => self.offers("key"),
            Action::Media { usage } => self.offers("media") && MEDIA.contains(usage),
            Action::HyperShift => self.offers("hypershift") && control.hypershift,
        };
        if offered {
            Ok(())
        } else {
            Err(Error::out_of_range(setting, format!("{action:?} is not offered for {}", control.id)))
        }
    }

    /// The bytes of an action, offered or not: whatever `decode` returns, encoded again, is the action it was read
    /// from.
    fn encode(&self, setting: &str, control: &Control, action: &Action) -> Result<Vec<u8>> {
        let refuse = |detail: String| Err(Error::out_of_range(setting, detail));
        let (kind, params): (u8, Vec<u8>) = match action {
            Action::Unknown { raw } => {
                // Written back exactly as read: type, the length the mouse claimed, parameters.
                if raw.len() < 2 || raw.len() > 2 + PARAM_WINDOW {
                    return refuse(format!("{} raw bytes is not a mapping", raw.len()));
                }
                let mut args = vec![self.config.profile, control.code, LAYER_DEFAULT];
                args.extend_from_slice(raw);
                args.resize(PARAMS_AT + PARAM_WINDOW, 0);
                return Ok(args);
            }
            Action::Scroll if control.wheel.is_some() => (TYPE_MOUSE, vec![control.code]),
            Action::Scroll => return refuse("only a wheel direction scrolls".into()),
            Action::Nothing => (TYPE_NOTHING, vec![]),
            Action::Mouse { button } if (1..=5).contains(button) => (TYPE_MOUSE, vec![*button]),
            Action::Mouse { button } => return refuse(format!("there is no mouse button {button}")),
            Action::Key { modifiers, key } => (TYPE_KEY, vec![*modifiers, *key]),
            Action::Media { usage } => (TYPE_MEDIA, be_bytes(*usage).to_vec()),
            Action::HyperShift => (TYPE_HYPERSHIFT, vec![0x00]),
        };
        let mut args = vec![self.config.profile, control.code, LAYER_DEFAULT, kind, params.len() as u8];
        args.extend_from_slice(&params);
        args.resize(PARAMS_AT + PARAM_WINDOW, 0);
        Ok(args)
    }
}

/// Reads an action from the arguments of an answer, trusting the type and never the reported length.
fn decode(control: &Control, args: &[u8]) -> Action {
    let kind = args[TYPE_AT];
    let p = &args[PARAMS_AT..PARAMS_AT + PARAM_WINDOW];
    match kind {
        TYPE_NOTHING => Action::Nothing,
        TYPE_MOUSE if control.wheel.is_some() && p[0] == control.code => Action::Scroll,
        TYPE_MOUSE if (1..=5).contains(&p[0]) => Action::Mouse { button: p[0] },
        TYPE_KEY => Action::Key { modifiers: p[0], key: p[1] },
        TYPE_MEDIA => Action::Media { usage: be_u16(p[0], p[1]) },
        // With another parameter it is not the HyperShift this build knows: kept byte for byte.
        TYPE_HYPERSHIFT if p[0] == 0 => Action::HyperShift,
        _ => Action::Unknown { raw: args[TYPE_AT..PARAMS_AT + PARAM_WINDOW].to_vec() },
    }
}

impl Feature for Buttons {
    fn name(&self) -> &'static str {
        "buttons"
    }

    fn settings(&self) -> Vec<SettingSpec> {
        self.config
            .controls
            .iter()
            .map(|control| SettingSpec {
                id: format!("{PREFIX}{}", control.id),
                name: Name::new(&control.name, &control.inside),
                kind: SettingKind::Action {
                    control: control.clone(),
                    actions: self.config.actions.clone(),
                    media: MEDIA.to_vec(),
                },
                readable: true,
                writable: !control.locked,
                // A locked control is never written, so a restore leaves it alone too.
                restorable: !control.locked,
                restore_order: 5,
            })
            .collect()
    }

    fn read(&self, link: &mut dyn Exchange, setting: &str) -> Result<Value> {
        let control = self.control(setting)?;
        let mut other = 0;
        // Every control is read with the same command, so a leftover answer for another control looks like this one's
        // to the link; the control it names tells, and it is asked again as the link asks again for any leftover.
        for _ in 0..LEFTOVER_READS {
            let answer = link.exchange(READ, &[self.config.profile, control.code, LAYER_DEFAULT])?;
            let args = args_of(&answer, PARAMS_AT + PARAM_WINDOW)?;
            if args[1] == control.code {
                return Ok(Value::Action(decode(control, args)));
            }
            other = args[1];
        }
        Err(Error::Mismatch {
            wanted: format!("{READ} for control 0x{:02X}", control.code),
            got: format!("control 0x{other:02X}"),
        })
    }

    fn plan_write(&self, setting: &str, before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        if let Value::Action(action) = value {
            self.check_offered(setting, self.control(setting)?, action)?;
        }
        self.plan_put_back(setting, before, value)
    }

    fn plan_put_back(&self, setting: &str, _before: Option<&Value>, value: &Value) -> Result<WritePlan> {
        let control = self.control(setting)?;
        if control.locked {
            return Err(Error::Forbidden(format!("{} is locked", control.id)));
        }
        let Value::Action(action) = value else { return Err(wrong_value(setting, value)) };
        Ok(WritePlan::one(WRITE, self.encode(setting, control, action)?))
    }

    fn writes(&self) -> Vec<Command> {
        vec![WRITE]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::fixture::Answering;

    fn control(id: &str, code: u8) -> Control {
        Control {
            id: id.into(),
            code,
            name: id.into(),
            inside: id.into(),
            place: None,
            locked: false,
            wheel: None,
            hypershift: false,
        }
    }

    fn feature() -> Buttons {
        let mut left = control("left", 0x01);
        left.locked = true;
        let mut down = control("wheel_down", 0x0A);
        down.wheel = Some("down".into());
        let mut hs = control("hypershift", 0x39);
        hs.hypershift = true;
        Buttons {
            config: Config {
                profile: 1,
                controls: vec![left, control("top", 0x60), down, hs],
                actions: ["mouse", "key", "media", "nothing", "hypershift"].map(String::from).to_vec(),
            },
        }
    }

    fn read(answer: &[u8], setting: &str) -> Value {
        let mut link = Answering::new(&[(READ, answer)]);
        feature().read(&mut link, setting).expect("reads")
    }

    #[test]
    fn media_is_two_bytes_although_the_mouse_claims_one() {
        let value = read(&[0x01, 0x60, 0x00, 0x0A, 0x01, 0x00, 0xCD, 0, 0, 0], "buttons.top");
        assert_eq!(value, Value::Action(Action::Media { usage: 0x00CD }), "play/pause, not 0x0000");
    }

    #[test]
    fn a_wheel_direction_set_to_its_own_id_scrolls() {
        let value = read(&[0x01, 0x0A, 0x00, 0x01, 0x01, 0x0A, 0, 0, 0, 0], "buttons.wheel_down");
        assert_eq!(value, Value::Action(Action::Scroll));
    }

    #[test]
    fn an_unknown_action_is_written_back_byte_for_byte() {
        let answer = [0x01, 0x60, 0x00, 0x0E, 0x03, 0x68, 0x00, 0x14, 0, 0];
        let value = read(&answer, "buttons.top");
        assert_eq!(value, Value::Action(Action::Unknown { raw: vec![0x0E, 0x03, 0x68, 0x00, 0x14, 0, 0] }));
        let plan = feature().plan_write("buttons.top", None, &value).expect("restorable");
        assert_eq!(plan.steps[0].args, answer.to_vec());
    }

    #[test]
    fn whatever_is_read_from_a_control_can_be_put_back() {
        // What other software may have left: actions the interface does not offer, each read, then written back.
        let cases: [(&str, u8, [u8; 7]); 7] = [
            ("buttons.top", 0x60, [0x0C, 0x01, 0x00, 0, 0, 0, 0]), // HyperShift on another control
            ("buttons.top", 0x60, [0x0C, 0x01, 0x02, 0, 0, 0, 0]), // an unknown kind of HyperShift
            ("buttons.top", 0x60, [0x0A, 0x02, 0x00, 0xB8, 0, 0, 0]), // a media code that is not offered
            ("buttons.top", 0x60, [0x02, 0x02, 0x01, 0x00, 0, 0, 0]), // a modifier alone
            ("buttons.top", 0x60, [0x01, 0x01, 0x09, 0, 0, 0, 0]), // a mouse button above 5
            ("buttons.wheel_down", 0x0A, [0x01, 0x01, 0x0A, 0, 0, 0, 0]),
            ("buttons.hypershift", 0x39, [0x00, 0x00, 0, 0, 0, 0, 0]),
        ];
        for (setting, code, mapping) in cases {
            let answer = [&[0x01, code, 0x00][..], &mapping].concat();
            let value = read(&answer, setting);
            let plan = feature().plan_put_back(setting, None, &value).expect("put back");
            assert_eq!(plan.steps[0].args, answer, "{value:?}");
        }
        assert!(feature().plan_put_back("buttons.left", None, &Value::Action(Action::Nothing)).is_err(), "locked");
    }

    #[test]
    fn a_leftover_answer_for_another_control_is_asked_for_again() {
        struct Leftover(usize);
        impl Exchange for Leftover {
            fn exchange(&mut self, command: Command, args: &[u8]) -> Result<crate::report::Report> {
                let request = crate::report::Report::request(0x1F, command, args)?;
                let code = if self.0 > 0 { 0x05 } else { args[1] };
                self.0 = self.0.saturating_sub(1);
                Ok(crate::report::Report::answer_to(&request, 0x02, &[1, code, 0, 0x01, 0x01, 0x03, 0, 0, 0, 0]))
            }
        }
        let value = feature().read(&mut Leftover(2), "buttons.top").expect("the third answer is this control's");
        assert_eq!(value, Value::Action(Action::Mouse { button: 3 }));
        assert!(matches!(feature().read(&mut Leftover(99), "buttons.top"), Err(Error::Mismatch { .. })));
    }

    #[test]
    fn a_key_is_written_with_length_two() {
        let key = Value::Action(Action::Key { modifiers: 0x01, key: 0x06 });
        let plan = feature().plan_write("buttons.top", None, &key).expect("ctrl+c");
        assert_eq!(plan.steps[0].args, vec![0x01, 0x60, 0x00, 0x02, 0x02, 0x01, 0x06, 0, 0, 0]);
    }

    #[test]
    fn what_the_product_does_not_offer_is_refused() {
        let f = feature();
        let write = |setting: &str, action: Action| f.plan_write(setting, None, &Value::Action(action));
        assert!(write("buttons.left", Action::Nothing).is_err(), "the left button is locked");
        assert!(write("buttons.top", Action::Key { modifiers: 0x01, key: 0 }).is_err(), "a modifier alone");
        assert!(write("buttons.top", Action::Mouse { button: 9 }).is_err(), "Windows ignores buttons above 5");
        assert!(write("buttons.top", Action::Media { usage: 0x0001 }).is_err(), "not a verified code");
        assert!(write("buttons.top", Action::Scroll).is_err(), "only the wheel scrolls");
        assert!(write("buttons.top", Action::HyperShift).is_err(), "only the HyperShift button");
        assert!(write("buttons.hypershift", Action::HyperShift).is_ok());
        assert!(write("buttons.wheel_down", Action::Scroll).is_ok());
    }
}
