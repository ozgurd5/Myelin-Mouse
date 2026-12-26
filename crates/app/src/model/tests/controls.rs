//! The light, the buttons, and what a mouse has beyond them.

use myelin_core::feature::{Name, SettingKind, Unit};
use myelin_core::value::percent_of;

use super::*;
use crate::frame::ScreenId;
use crate::model::lighting::{self, Kind as Light, PRESETS};
use crate::model::{buttons, keys};

const BRIGHTNESS: &str = "lighting.wheel.brightness";
const HYPERSHIFT: &str = "buttons.hypershift";
const WHEEL_UP: &str = "buttons.wheel_up";
const FIRST: u8 = 0x04;

fn red() -> Rgb {
    PRESETS[2].0
}

fn blue() -> Rgb {
    PRESETS[6].0
}

impl Rig {
    /// Chooses something, and waits until it is written.
    fn chooses(&mut self, choose: impl FnOnce(&mut Model, &Worker)) {
        choose(&mut self.model, &self.worker);
        self.settled();
        // What is remembered of the light comes apart from the end of the write.
        self.until("the light is remembered", |m| match m.effect() {
            Some(Effect::Off | Effect::Unknown { .. }) => true,
            lit => m.snapshot.lighting.get(LIGHT).and_then(|memory| memory.lit.as_ref()) == lit,
        });
    }

    fn wrote_effects(&self) -> usize {
        self.mouse.take_seen().iter().filter(|seen| (seen.command.class, seen.command.id) == (0x0F, 0x02)).count()
    }

    /// The same mouse with other settings, as another file would describe it.
    fn has_only(&mut self, settings: Vec<SettingSpec>) {
        let mouse = MouseInfo { settings, ..self.model.mouse().expect("a mouse").clone() };
        self.told(Event::Mouse(mouse));
    }
}

fn spec(id: &str, kind: SettingKind) -> SettingSpec {
    let name = Name::plain(id);
    SettingSpec { id: id.into(), name, kind, readable: true, writable: true, restorable: true, restore_order: 1 }
}

// The light.

#[test]
fn an_effect_is_chosen_with_the_color_last_used_with_it() {
    let mut rig = Rig::ready();
    assert_eq!(rig.model.effect(), Some(&Effect::Spectrum));
    rig.chooses(|m, w| m.choose_effect(w, Light::Static));
    assert_eq!(rig.model.effect(), Some(&Effect::Static { colour: green() }), "no color was used before");
    rig.chooses(|m, w| m.choose_color(w, red()));
    rig.chooses(|m, w| m.choose_effect(w, Light::Breathing));
    assert_eq!(rig.model.effect(), Some(&Effect::Breathing { colour: red() }), "the one on the screen");
    rig.chooses(|m, w| m.choose_color(w, blue()));
    rig.chooses(|m, w| m.choose_effect(w, Light::Static));
    assert_eq!(rig.model.effect(), Some(&Effect::Static { colour: red() }), "each keeps its own");
    rig.chooses(|m, w| m.choose_effect(w, Light::Wave));
    assert_eq!(rig.model.effect(), Some(&Effect::Wave));
    rig.chooses(|m, w| m.choose_effect(w, Light::Breathing));
    assert_eq!(rig.model.effect(), Some(&Effect::Breathing { colour: blue() }), "also after one without a color");
    assert_eq!(rig.last(), (Kind::Done, "Wheel light set to Breathing, #0A84FF", Some(Help::Undo)));
    rig.end();
}

#[test]
fn the_reactive_effect_keeps_its_speed() {
    let mut rig = Rig::ready();
    rig.chooses(|m, w| m.choose_speed(w, 1));
    assert_eq!(rig.model.effect(), Some(&Effect::Spectrum), "one without a speed gets none");
    rig.chooses(|m, w| m.choose_effect(w, Light::Reactive));
    assert_eq!(rig.model.effect(), Some(&Effect::Reactive { colour: green(), speed: 3 }));
    rig.chooses(|m, w| m.choose_speed(w, 1));
    rig.chooses(|m, w| m.choose_color(w, red()));
    rig.chooses(|m, w| m.choose_effect(w, Light::Spectrum));
    rig.chooses(|m, w| m.choose_effect(w, Light::Reactive));
    assert_eq!(rig.model.effect(), Some(&Effect::Reactive { colour: red(), speed: 1 }));
    rig.end();
}

#[test]
fn what_is_chosen_already_is_not_written_again() {
    let mut rig = Rig::ready();
    rig.chooses(|m, w| m.choose_effect(w, Light::Static));
    assert_eq!(rig.wrote_effects(), 1);
    rig.chooses(|m, w| m.choose_effect(w, Light::Static));
    rig.chooses(|m, w| m.choose_color(w, green()));
    rig.chooses(|m, w| m.choose_speed(w, 2));
    assert_eq!(rig.wrote_effects(), 0);
    rig.chooses(|m, w| m.choose_effect(w, Light::Spectrum));
    rig.chooses(|m, w| m.choose_color(w, red()));
    assert_eq!((rig.model.effect(), rig.wrote_effects()), (Some(&Effect::Spectrum), 1), "one without a color");
    rig.end();
}

#[test]
fn a_color_chosen_while_an_effect_is_written_is_that_effects() {
    let mut rig = Rig::ready();
    rig.mouse.stop_at_write();
    rig.model.choose_effect(&rig.worker, Light::Breathing);
    assert!(rig.mouse.stopped());
    assert_eq!(rig.model.value(LIGHT), Some(&Value::Effect(Effect::Spectrum)));
    rig.model.choose_color(&rig.worker, blue());
    rig.mouse.go();
    rig.settled();
    assert_eq!(rig.model.value(LIGHT), Some(&Value::Effect(Effect::Breathing { colour: blue() })));
    rig.until("the color is remembered", |m| m.snapshot.lighting[LIGHT].colours.get("breathing") == Some(&blue()));

    rig.mouse.stop_at_write();
    rig.model.choose_color(&rig.worker, red());
    assert!(rig.mouse.stopped());
    rig.model.choose_effect(&rig.worker, Light::Breathing);
    assert_eq!(rig.model.effect(), Some(&Effect::Breathing { colour: red() }), "not the one remembered until now");
    rig.mouse.go();
    rig.settled();
    rig.end();
}

#[test]
fn the_light_comes_back_as_it_was() {
    let mut rig = Rig::ready();
    rig.chooses(|m, w| m.choose_effect(w, Light::Reactive));
    rig.chooses(|m, w| m.choose_speed(w, 4));
    let lit = Effect::Reactive { colour: green(), speed: 4 };
    assert_eq!(rig.model.light_switch(), Some(Effect::Off));
    rig.chooses(Model::switch_light);
    assert_eq!((rig.model.effect(), rig.model.light_switch()), (Some(&Effect::Off), Some(lit.clone())));
    rig.chooses(Model::switch_light);
    assert_eq!(rig.model.effect(), Some(&lit));
    rig.end();
}

#[test]
fn a_light_that_was_never_seen_on_is_not_offered() {
    let mouse = Recorded::new();
    mouse.hold(Cell::EFFECT, &[0; 10]);
    let mut rig = Rig::start(mouse);
    assert_eq!(rig.model.light_switch(), None, "not read yet");
    rig.until("everything is read", |m| m.connection() == Connection::Ready);
    assert_eq!((rig.model.effect(), rig.model.light_switch()), (Some(&Effect::Off), None));
    rig.wrote_effects();
    rig.model.switch_light(&rig.worker);
    rig.settled();
    assert_eq!(rig.wrote_effects(), 0);
    rig.end();
}

#[test]
fn an_effect_of_other_software_is_none_of_the_six_and_undo_brings_it_back() {
    let mouse = Recorded::new();
    // The wave the other way round.
    let other = [0x04, 0x02, 0x28, 0, 0, 0, 0, 0, 0, 0];
    mouse.hold(Cell::EFFECT, &other);
    let mut rig = Rig::start(mouse);
    rig.until("everything is read", |m| m.connection() == Connection::Ready);
    let held = rig.model.effect().cloned().expect("an effect");
    assert_eq!((Light::of(&held), lighting::color_of(&held)), (None, None));
    assert_eq!(rig.model.light_switch(), Some(Effect::Off));
    rig.chooses(|m, w| m.choose_effect(w, Light::Wave));
    assert_eq!(rig.model.effect(), Some(&Effect::Wave), "the one of the six is another one");
    rig.help();
    rig.settled();
    assert_eq!(rig.mouse.holds(Cell::EFFECT), other);
    rig.end();
}

#[test]
fn a_mouse_has_the_effects_and_the_brightness_that_its_file_says() {
    let mut rig = Rig::ready();
    let light = rig.model.light().expect("a light");
    assert_eq!((light.effect.as_str(), light.brightness.as_deref()), (LIGHT, Some(BRIGHTNESS)));
    let names: Vec<_> = light.kinds.iter().map(|kind| kind.name()).collect();
    assert_eq!(names, ["Off", "Static", "Breathing", "Spectrum", "Wave", "Reactive"]);
    let effect = |zone: &str| {
        let kind = SettingKind::Effect { zone: zone.into(), effects: vec!["wave".into(), "off".into()] };
        spec(&format!("lighting.{zone}.effect"), kind)
    };
    let level = |zone: &str| spec(&format!("lighting.{zone}.brightness"), SettingKind::Level { min: 0 });
    rig.has_only(vec![effect("logo"), effect("wheel"), level("wheel")]);
    let light = rig.model.light().expect("a light");
    assert_eq!(
        (light.effect.as_str(), light.brightness),
        ("lighting.logo.effect", None),
        "the first, and only its own"
    );
    assert_eq!(light.kinds, [Light::Off, Light::Wave]);
    rig.has_only(vec![]);
    let has: Vec<_> = SCREENS.into_iter().filter(|s| rig.model.has_screen(*s)).collect();
    assert_eq!(has, [ScreenId::Overview, ScreenId::Performance, ScreenId::Device], "these a mouse always has");
    assert_eq!((rig.model.light(), rig.model.effect(), rig.model.light_switch()), (None, None, None));
    rig.leave();
}

// The buttons.

#[test]
fn each_control_can_be_given_what_makes_sense_for_it() {
    use buttons::Kind::{HyperShift, Key, Media, Mouse, Nothing, Scroll};
    let mut rig = Rig::ready();
    let kinds = |rig: &Rig, id: &str| rig.model.buttons().find(|b| b.setting == id).expect("a control").kinds();
    assert_eq!(rig.model.buttons().count(), 9);
    assert_eq!(kinds(&rig, TOP), [Mouse, Key, Media, Nothing]);
    assert_eq!(kinds(&rig, WHEEL_UP), [Scroll, Mouse, Key, Media, Nothing]);
    assert_eq!(kinds(&rig, HYPERSHIFT), [Mouse, Key, Media, Nothing, HyperShift]);
    for button in rig.model.buttons() {
        let codes: Vec<_> = words::MEDIA.iter().map(|(code, ..)| *code).collect();
        assert_eq!(button.media(), codes, "every one that has a name, as they are listed");
        for kind in button.kinds() {
            assert!(!kind.name().is_empty());
        }
    }
    // A mouse whose file offers less.
    let offers = |rig: &mut Rig, offered: &[&str]| {
        let mut specs = rig.model.specs.clone();
        for spec in &mut specs {
            if let SettingKind::Action { actions, media, .. } = &mut spec.kind {
                *actions = offered.iter().map(|&action| action.into()).collect();
                *media = vec![0x00E2, 0x00CD];
            }
        }
        rig.has_only(specs);
        (kinds(rig, HYPERSHIFT), kinds(rig, WHEEL_UP))
    };
    assert_eq!(offers(&mut rig, &["key"]), (vec![Key], vec![Scroll, Key]));
    assert_eq!(offers(&mut rig, &[]), (vec![], vec![Scroll]));
    assert_eq!(rig.model.buttons().next().expect("one").media(), [0x00CD, 0x00E2]);
    rig.leave();
}

#[test]
fn a_control_that_does_its_usual_job_is_not_changed() {
    let mouse = Recorded::new();
    for (code, click) in [(FIRST, 4), (0x05, 5)] {
        mouse.hold(Cell::button(code), &[0x01, 1, click, 0, 0, 0, 0]);
    }
    mouse.hold(Cell::button(0x39), &[0x0C, 1, 0, 0, 0, 0, 0]);
    let mut rig = Rig::start(mouse);
    let changed = |m: &Model| m.buttons().filter(|b| m.is_changed(b)).map(|b| b.setting.to_owned()).collect::<Vec<_>>();
    rig.until("everything is read", |m| m.connection() == Connection::Ready);
    assert_eq!(changed(&rig.model), [TOP], "the top one has no usual job");
    // The mouse comes again, and nothing is read yet.
    rig.has_only(rig.model.specs.clone());
    assert_eq!(changed(&rig.model), Vec::<String>::new(), "what is not read is not said to be changed");
    rig.told(Event::Value(ValueRead {
        setting: "buttons.left".into(),
        value: Value::Action(Action::Mouse { button: 1 }),
    }));
    let to = |action| Value::Action(action);
    for (setting, value) in [
        ("buttons.right", to(Action::Mouse { button: 1 })),
        (WHEEL_UP, to(Action::Nothing)),
        (HYPERSHIFT, to(Action::Mouse { button: 3 })),
        (TOP, to(Action::Mouse { button: 3 })),
    ] {
        rig.told(Event::Value(ValueRead { setting: setting.into(), value }));
    }
    assert_eq!(changed(&rig.model), ["buttons.right", WHEEL_UP, HYPERSHIFT, TOP]);
    rig.leave();
}

#[test]
fn an_action_of_other_software_is_named_and_kept_with_its_bytes() {
    let mouse = Recorded::new();
    mouse.hold(Cell::button(0x60), &[0x0E, 3, 0x68, 0, 0, 0, 0]);
    let mut rig = Rig::start(mouse);
    rig.until("everything is read", |m| m.connection() == Connection::Ready);
    let action = rig.model.action(TOP).expect("an action");
    assert_eq!((buttons::Kind::of(action), rig.model.words().action(action)), (None, "Set by other software".into()));
    assert_eq!(words::bytes(action).as_deref(), Some("0E 03 68 00 00 00 00"));
    assert_eq!(words::bytes(&Action::Nothing), None);
    assert_eq!(rig.model.set_by_others().as_deref(), Some("the top button"));
    rig.model.write(&rig.worker, TOP, Value::Action(Action::Nothing));
    assert_eq!((rig.model.action(TOP), rig.model.set_by_others()), (Some(&Action::Nothing), None), "as it is shown");
    rig.settled();
    rig.help();
    rig.settled();
    assert_eq!(rig.mouse.holds(Cell::button(0x60)), [0x0E, 3, 0x68, 0, 0, 0, 0]);
    rig.end();
}

#[test]
fn every_kind_and_every_recorded_key_is_taken_by_the_mouse() {
    let mut rig = Rig::ready();
    let alt_gr = keys::modifier(0xE038).expect("a modifier");
    let e = keys::recorded(0x12, alt_gr).expect("a key");
    for (action, says) in [
        (e, "Top button set to Right Alt+E"),
        (keys::recorded(0x54, 0x04).expect("a key"), "Top button set to Alt+Print Screen"),
        (Action::Mouse { button: 5 }, "Top button set to Forward"),
        (Action::Media { usage: 0x0192 }, "Top button set to Calculator"),
        (Action::Nothing, "Top button set to Nothing"),
    ] {
        rig.change(TOP, Value::Action(action.clone()));
        assert_eq!((rig.last().1, rig.model.action(TOP)), (says, Some(&action)));
    }
    rig.change(TOP, Value::Action(keys::recorded(0x12, alt_gr).expect("a key")));
    assert_eq!(rig.mouse.holds(Cell::button(0x60))[..4], [0x02, 2, 0x40, 0x08], "the right one, not the left");
    rig.end();
}

// What a mouse has beyond them.

const SCREENS: [ScreenId; 6] = ScreenId::ALL;

#[test]
fn the_verified_mouse_has_every_screen_and_nothing_more() {
    let rig = Rig::ready();
    for screen in SCREENS {
        assert!(rig.model.has_screen(screen) && rig.model.also_on(screen).is_empty(), "{}", screen.name());
    }
    rig.end();
}

#[test]
fn a_setting_of_its_own_stands_on_the_screen_its_name_says_else_on_device() {
    let mut rig = Rig::ready();
    let range = || SettingKind::Range { min: 1, max: 10, step: 1, unit: Unit::None };
    let choice = SettingKind::Choice { values: vec![1, 2], unit: Unit::None };
    rig.has_only(vec![
        spec("power.wake_on_lift", SettingKind::Switch),
        spec("battery.voltage", SettingKind::Readout { unit: Unit::None }),
        spec(SLEEP, range()),
        spec("tilt_wheel_speed", range()),
        spec("performance.lift_off", choice),
        spec("sensitivity.sniper", SettingKind::Dpi { min: 100, max: 18000 }),
        spec("tilt.effect", SettingKind::Identity),
    ]);
    let on = |screen| rig.model.also_on(screen).iter().map(|spec| spec.id.as_str()).collect::<Vec<_>>();
    assert_eq!(on(ScreenId::Power), ["power.wake_on_lift", "battery.voltage"]);
    assert_eq!(on(ScreenId::Device), ["tilt_wheel_speed"]);
    assert_eq!(on(ScreenId::Performance), ["performance.lift_off"], "a DPI has no general control");
    assert_eq!([ScreenId::Overview, ScreenId::Buttons, ScreenId::Lighting].map(|s| on(s).len()), [0; 3]);
    let has: Vec<_> = SCREENS.into_iter().filter(|s| rig.model.has_screen(*s)).collect();
    assert_eq!(has, [ScreenId::Overview, ScreenId::Performance, ScreenId::Power, ScreenId::Device]);
    rig.leave();
}

#[test]
fn a_second_light_can_at_least_be_dimmed() {
    let mut rig = Rig::ready();
    let light = |zone: &str| {
        let effect = SettingKind::Effect { zone: zone.into(), effects: vec!["off".into()] };
        let id = |what: &str| format!("lighting.{zone}.{what}");
        [spec(&id("effect"), effect), spec(&id("brightness"), SettingKind::Level { min: 0 })]
    };
    rig.has_only([light("wheel"), light("logo")].concat());
    let also: Vec<_> = rig.model.also_on(ScreenId::Lighting).iter().map(|spec| spec.id.as_str()).collect();
    assert_eq!(also, ["lighting.logo.brightness"]);
    rig.leave();
}

#[test]
fn what_is_typed_is_what_the_mouse_takes() {
    let mut rig = Rig::ready();
    for (setting, text, says) in [
        (SLEEP, "4,5", "Sleep timer set to 4 min 30 s"),
        (SLEEP, "60", "Sleep timer set to 15 min"),
        (LOW_POWER, "0", "Low power mode threshold set to 1%"),
        (BRIGHTNESS, "41%", "Wheel light brightness set to 41%"),
    ] {
        let value = rig.model.typed(setting, text).expect("a number");
        rig.change(setting, value);
        rig.until("it is written", |m| m.writing(setting).is_none());
        assert_eq!(rig.last().1, says);
    }
    let Some(Value::Level(level)) = rig.model.value(BRIGHTNESS) else { panic!("a level") };
    assert_eq!(percent_of(*level), 41);
    // 13 and 14 of 255 are both 5%.
    rig.change(LOW_POWER, Value::Level(14));
    rig.until("it is written", |m| m.writing(LOW_POWER).is_none());
    assert_eq!(rig.model.typed(LOW_POWER, "5"), Some(Value::Level(14)), "what is shown means what is there");
    assert_eq!(rig.model.typed(LOW_POWER, "6"), Some(Value::Level(15)));
    rig.end();
}

#[test]
fn every_control_whose_name_does_not_say_it_has_its_place() {
    let rig = Rig::ready();
    let words = rig.model.words();
    let places: Vec<_> = rig.model.buttons().map(|button| words.place(button.setting)).collect();
    assert_eq!(places.iter().flatten().count(), 7, "all but the left and the right button: {places:?}");
    assert_eq!(words.place(TOP), Some("Behind the wheel."));
    assert_eq!((words.place("buttons.left"), words.place(SLEEP)), (None, None));
}
