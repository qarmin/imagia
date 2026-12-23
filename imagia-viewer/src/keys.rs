//! What the keys do: the actions with their names in the configuration, the default bindings, commands of the user.

use std::collections::BTreeMap;

use zelazo::{
    app::{ChordError, Key, KeyChord, Modifiers},
    ir::named_enum,
};

use crate::{config::UserCommand, services::report};

named_enum! {
    /// What a key can do; the names are those of the `bindings` table.
    pub enum Action: "action" {
        ToggleFullscreen => "toggle_fullscreen",
        Escape => "escape",
        Next => "img_next",
        Previous => "img_prev",
        OriginalSize => "img_orig",
        FitStretch => "img_fit",
        FitBest => "img_fit_best",
        Delete => "img_del",
        Copy => "img_copy",
        Pan => "pan",
        PanVertically => "pan_vert",
        PanHorizontally => "pan_hor",
        PlayFolder => "play_anim",
        Present => "play_present",
        PresentShuffled => "play_present_rnd",
        ToggleAntialias => "toggle_antialias",
        AutomaticAntialias => "automatic_antialias",
        ZoomIn => "zoom_in",
        ZoomOut => "zoom_out",
        PanLeft => "pan_left",
        PanRight => "pan_right",
        PanUp => "pan_up",
        PanDown => "pan_down",
    }
}

impl Action {
    pub const fn default_keys(self) -> &'static [&'static str] {
        match self {
            Self::ToggleFullscreen => &["F11", "Return"],
            Self::Escape => &["Escape"],
            Self::Next => &["D", "Right", "PageDown"],
            Self::Previous => &["A", "Left", "PageUp"],
            Self::OriginalSize => &["Q", "1"],
            Self::FitStretch => &["F"],
            Self::FitBest => &["E"],
            Self::Delete => &["Delete"],
            Self::Copy => &["CmdCtrl+C"],
            Self::Pan => &["Space"],
            Self::PlayFolder => &["Alt+A", "Alt+V"],
            Self::Present => &["P"],
            Self::PresentShuffled => &["Alt+P"],
            Self::ToggleAntialias => &["S"],
            Self::AutomaticAntialias => &["Alt+S"],
            Self::PanVertically
            | Self::PanHorizontally
            | Self::ZoomIn
            | Self::ZoomOut
            | Self::PanLeft
            | Self::PanRight
            | Self::PanUp
            | Self::PanDown => &[],
        }
    }
}

/// Spellings of emulsion's configuration that a [`KeyChord`] does not know.
const KEY_ALIASES: [(&str, &str); 3] = [("add", PLUS), ("subtract", "-"), ("cmdctrl", COMMAND_KEY)];
const PLUS: &str = "+";
const COMMAND_KEY: &str = if cfg!(target_os = "macos") { "Meta" } else { "Ctrl" };

pub fn parse_chord(text: &str) -> Result<KeyChord, ChordError> {
    let words: Vec<&str> = text
        .split('+')
        .map(str::trim)
        .map(|word| {
            let alias = KEY_ALIASES.iter().find(|(name, _)| name.eq_ignore_ascii_case(word));
            alias.map_or(word, |(_, meaning)| meaning)
        })
        .collect();
    // `Ctrl++` is how a chord writes the plus key, and `++` the key alone.
    let mut spelled = words.join("+");
    if spelled == PLUS {
        spelled.push_str(PLUS);
    }
    let chord: KeyChord = spelled.parse()?;
    Ok(normal(chord.key, chord.modifiers))
}

/// Shift never tells two bindings apart, and a letter is the same key with it.
fn normal(key: Key, modifiers: Modifiers) -> KeyChord {
    let key = match key {
        Key::Char(' ') => Key::Space,
        Key::Char(c) => Key::Char(c.to_lowercase().next().unwrap_or(c)),
        other => other,
    };
    KeyChord::new(
        key,
        Modifiers {
            shift: false,
            ..modifiers
        },
    )
}

/// Every binding in effect.
#[derive(Debug, Default)]
pub struct Keymap {
    actions: Vec<(KeyChord, Action)>,
    /// With the index of the command in the configuration.
    commands: Vec<(KeyChord, usize)>,
}

impl Keymap {
    /// The bindings of the configuration, the default ones for actions it does not name. What cannot be read is
    /// reported and left out.
    pub fn new(bindings: &BTreeMap<String, Vec<String>>, commands: &[UserCommand]) -> Self {
        for name in bindings.keys().filter(|name| name.parse::<Action>().is_err()) {
            report(&format!("no action is called {name:?} in [bindings]"));
        }
        let mut map = Self::default();
        for &action in Action::ALL {
            match bindings.get(action.as_str()) {
                Some(keys) => map.actions.extend(chords(keys).map(|chord| (chord, action))),
                None => map
                    .actions
                    .extend(chords(action.default_keys()).map(|chord| (chord, action))),
            }
        }
        for (index, command) in commands.iter().enumerate() {
            map.commands.extend(chords(&command.input).map(|chord| (chord, index)));
        }
        map
    }

    /// The chord as the bindings spell it, when something is bound to it.
    pub fn bound(&self, key: Key, modifiers: Modifiers) -> Option<KeyChord> {
        let chord = normal(key, modifiers);
        let bound = self.actions.iter().any(|(bound, _)| *bound == chord)
            || self.commands.iter().any(|(bound, _)| *bound == chord);
        bound.then_some(chord)
    }

    pub fn actions(&self, chord: KeyChord) -> Vec<Action> {
        let bound = self.actions.iter().filter(|(bound, _)| *bound == chord);
        bound.map(|(_, action)| *action).collect()
    }

    /// The actions a released key may have been holding, whatever modifiers are down by now.
    pub fn actions_of_key(&self, key: Key) -> Vec<Action> {
        let key = normal(key, Modifiers::NONE).key;
        let bound = self.actions.iter().filter(|(bound, _)| bound.key == key);
        bound.map(|(_, action)| *action).collect()
    }

    pub fn commands(&self, chord: KeyChord) -> Vec<usize> {
        let bound = self.commands.iter().filter(|(bound, _)| *bound == chord);
        bound.map(|(_, index)| *index).collect()
    }

    /// The keys of an action as the help shows them.
    pub fn keys_of(&self, action: Action) -> Vec<String> {
        let bound = self.actions.iter().filter(|(_, bound)| *bound == action);
        bound.map(|(chord, _)| chord.to_string()).collect()
    }
}

fn chords(keys: &[impl AsRef<str>]) -> impl Iterator<Item = KeyChord> {
    keys.iter().filter_map(|text| {
        parse_chord(text.as_ref())
            .inspect_err(|error| report(&format!("the key {:?} is left out: {error}", text.as_ref())))
            .ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Modifiers = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    const ALT: Modifiers = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    const SHIFT: Modifiers = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };

    fn default_map() -> Keymap {
        Keymap::new(&BTreeMap::new(), &[])
    }

    fn hit(map: &Keymap, key: Key, modifiers: Modifiers) -> Vec<Action> {
        map.bound(key, modifiers)
            .map(|chord| map.actions(chord))
            .unwrap_or_default()
    }

    #[test]
    fn every_default_key_is_readable() {
        let map = default_map();
        for &action in Action::ALL {
            assert_eq!(map.keys_of(action).len(), action.default_keys().len(), "{action:?}");
        }
    }

    #[test]
    fn modifiers_other_than_shift_have_to_match() {
        let map = default_map();
        assert_eq!(hit(&map, Key::Char('a'), Modifiers::NONE), [Action::Previous]);
        assert_eq!(hit(&map, Key::Char('A'), SHIFT), [Action::Previous]);
        assert_eq!(hit(&map, Key::Char('a'), ALT), [Action::PlayFolder]);
        assert_eq!(hit(&map, Key::Char('a'), CTRL), []);
        assert_eq!(hit(&map, Key::Enter, Modifiers::NONE), [Action::ToggleFullscreen]);
    }

    #[test]
    fn the_names_emulsion_gives_keys_are_understood() {
        assert_eq!(parse_chord("add").unwrap().key, Key::Char('+'));
        assert_eq!(
            parse_chord("Ctrl + Subtract").unwrap(),
            KeyChord::new(Key::Char('-'), CTRL)
        );
        assert_eq!(parse_chord("space").unwrap().key, Key::Space);
        assert_eq!(parse_chord("Alt+Return").unwrap(), KeyChord::new(Key::Enter, ALT));
    }

    #[test]
    fn a_configured_action_loses_its_default_keys_and_an_unreadable_key_is_skipped() {
        let bindings = BTreeMap::from([
            ("img_next".to_owned(), vec!["N".to_owned(), "Hyper+Q".to_owned()]),
            ("zoom_in".to_owned(), vec!["add".to_owned()]),
        ]);
        let map = Keymap::new(&bindings, &[]);
        assert_eq!(hit(&map, Key::Char('n'), Modifiers::NONE), [Action::Next]);
        assert_eq!(hit(&map, Key::Right, Modifiers::NONE), []);
        assert_eq!(hit(&map, Key::Char('+'), SHIFT), [Action::ZoomIn]);
        assert_eq!(hit(&map, Key::Left, Modifiers::NONE), [Action::Previous]);
    }
}
