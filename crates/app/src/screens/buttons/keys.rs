//! What the recorder shows, from the keys it is told: a shortcut, or what is held without a key yet.

use crate::model::keys;

/// The bits of the modifiers, and the key by the number the mouse has for it.
pub type Shortcut = (u8, u8);

/// Nothing in here is written: that is done with "Use this key".
#[derive(Debug, Default)]
pub struct Recording {
    key: Option<Shortcut>,
    /// Modifiers without a key.
    alone: u8,
    down: u8,
    /// The last key was one that the mouse cannot send.
    refused: bool,
}

/// What stands in the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Nothing,
    Alone(u8),
    Shortcut(Shortcut),
}

impl Recording {
    /// `holds` is the shortcut that the control has already: it stands there until another one is recorded.
    pub fn shown(&self, holds: Option<Shortcut>) -> Shown {
        match (self.alone, self.key.or(holds)) {
            (0, None) => Shown::Nothing,
            (0, Some(shortcut)) => Shown::Shortcut(shortcut),
            (alone, _) => Shown::Alone(alone),
        }
    }

    /// Whether to say that the last key cannot be sent; the next one takes that away.
    pub fn is_refused(&self) -> bool {
        self.refused
    }

    /// These modifiers are down now. Only one more begins something new: a shortcut is let go of key by key, and stays
    /// what it is meanwhile. Once nothing is down, a shortcut from before counts again.
    pub fn held(&mut self, bits: u8, holds: Option<Shortcut>) {
        if bits & !self.down != 0 {
            (self.alone, self.refused) = (bits, false);
        } else if bits == 0 && self.key.or(holds).is_some() {
            self.alone = 0;
        }
        self.down = bits;
    }

    /// A key was pressed; `None` is one that the mouse cannot send, and the field keeps what it had.
    pub fn pressed(&mut self, shortcut: Option<Shortcut>) {
        match shortcut {
            Some((held, key)) => *self = Self { key: Some((held, key)), down: held, ..Self::default() },
            None => self.refused = true,
        }
    }

    /// A key from the list, with the modifiers that stand in the field.
    pub fn listed(&mut self, key: u8, holds: Option<Shortcut>) {
        let modifiers = match self.shown(holds) {
            Shown::Nothing => 0,
            Shown::Alone(modifiers) | Shown::Shortcut((modifiers, _)) => modifiers,
        };
        *self = Self { key: Some((modifiers, key)), ..Self::default() };
    }
}

impl Shown {
    pub fn text(self, system: &dyn myelin_host::System) -> Option<String> {
        match self {
            Self::Nothing => None,
            Self::Alone(modifiers) => Some(keys::held(modifiers)),
            Self::Shortcut((modifiers, key)) => Some(keys::shortcut(modifiers, key, system)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: u8 = 0x01;
    const SHIFT: u8 = 0x02;
    const C: u8 = 0x06;
    const F13: u8 = 0x68;

    #[test]
    fn a_shortcut_stays_while_it_is_let_go_of() {
        let mut keys = Recording::default();
        keys.held(CTRL, None);
        assert_eq!(keys.shown(None), Shown::Alone(CTRL));
        keys.held(CTRL | SHIFT, None);
        keys.pressed(Some((CTRL | SHIFT, C)));
        for held in [CTRL, 0] {
            keys.held(held, None);
            assert_eq!(keys.shown(None), Shown::Shortcut((CTRL | SHIFT, C)));
        }
    }

    #[test]
    fn what_was_there_before_comes_back_after_a_modifier_alone() {
        let mut keys = Recording::default();
        keys.pressed(Some((0, C)));
        keys.held(SHIFT, None);
        assert_eq!(keys.shown(None), Shown::Alone(SHIFT));
        keys.held(0, None);
        assert_eq!(keys.shown(None), Shown::Shortcut((0, C)));
        // The same with what the control holds.
        let (mut keys, holds) = (Recording::default(), Some((CTRL, F13)));
        keys.held(SHIFT, holds);
        keys.held(0, holds);
        assert_eq!(keys.shown(holds), Shown::Shortcut((CTRL, F13)));
    }

    #[test]
    fn a_modifier_alone_waits_for_its_key_when_there_was_nothing() {
        let mut keys = Recording::default();
        for held in [CTRL, CTRL | SHIFT, SHIFT, 0] {
            keys.held(held, None);
        }
        assert_eq!(keys.shown(None), Shown::Alone(CTRL | SHIFT), "all that were down together");
        keys.listed(F13, None);
        assert_eq!(keys.shown(None), Shown::Shortcut((CTRL | SHIFT, F13)));
        keys.held(CTRL, None);
        keys.pressed(Some((CTRL, C)));
        assert_eq!(keys.shown(None), Shown::Shortcut((CTRL, C)));
    }

    #[test]
    fn a_key_from_the_list_keeps_the_modifiers_in_the_field() {
        let mut keys = Recording::default();
        keys.listed(F13, None);
        assert_eq!(keys.shown(None), Shown::Shortcut((0, F13)));
        keys.pressed(Some((CTRL, C)));
        keys.listed(F13, None);
        assert_eq!(keys.shown(None), Shown::Shortcut((CTRL, F13)));
        let mut keys = Recording::default();
        keys.listed(F13, Some((SHIFT, C)));
        assert_eq!(keys.shown(None), Shown::Shortcut((SHIFT, F13)));
    }

    #[test]
    fn a_key_the_mouse_cannot_send_is_told_until_the_next_one() {
        let next: [fn(&mut Recording); 3] =
            [|keys| keys.pressed(Some((0, F13))), |keys| keys.held(CTRL | SHIFT, None), |keys| keys.listed(F13, None)];
        for next in next {
            let mut keys = Recording::default();
            keys.held(CTRL, None);
            keys.pressed(Some((CTRL, C)));
            assert!(!keys.is_refused());
            keys.pressed(None);
            keys.held(0, None);
            assert_eq!(
                (keys.shown(None), keys.is_refused()),
                (Shown::Shortcut((CTRL, C)), true),
                "let go of, it stays"
            );
            next(&mut keys);
            assert!(!keys.is_refused());
        }
    }
}
