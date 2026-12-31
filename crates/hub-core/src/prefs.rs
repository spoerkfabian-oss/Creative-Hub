//! What the user chooses on the settings page.

use serde_json::{json, Map, Value};

/// A choice with a fixed list of answers, each with a name in the settings file and one for the
/// window.
pub trait Choice: Copy + PartialEq + Default + 'static {
    /// All answers, in the order of the window.
    const ALL: &'static [Self];
    /// Its name in the settings file; never changes.
    fn key(self) -> &'static str;
    /// Its name in the window.
    fn label(self) -> &'static str;
    /// The answer with this name in the settings file.
    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.key() == key)
    }
}

/// Declares an enum with its default answer, and its [`Choice`].
macro_rules! choice {
    ($(#[$doc:meta])* $name:ident, $default:ident { $($(#[$d:meta])* $answer:ident = $key:literal, $label:literal;)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($(#[$d])* $answer,)* }

        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
        }

        impl Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$answer,)*];
            fn key(self) -> &'static str {
                match self { $(Self::$answer => $key,)* }
            }
            fn label(self) -> &'static str {
                match self { $(Self::$answer => $label,)* }
            }
        }
    };
}

choice!(
    /// Dark or light.
    Mode, Dark {
        /// Always dark.
        Dark = "dark", "Dark";
        /// Always light.
        Light = "light", "Light";
        /// As the system is set.
        System = "system", "Like the system";
    }
);

choice!(
    /// The colour of what stands out.
    Accent, Blue {
        /// The suite's blue.
        Blue = "blue", "Blue";
        /// Green.
        Green = "green", "Green";
        /// Orange.
        Orange = "orange", "Orange";
        /// Red.
        Red = "red", "Red";
        /// Purple.
        Purple = "purple", "Purple";
        /// No colour.
        Gray = "gray", "Gray";
    }
);

choice!(
    /// Size of the text.
    TextSize, Normal {
        /// A little smaller.
        Small = "small", "Small";
        /// As designed.
        Normal = "normal", "Normal";
        /// Easier to read.
        Large = "large", "Large";
    }
);

impl TextSize {
    /// How much larger the text is than designed.
    pub fn factor(self) -> f32 {
        match self {
            TextSize::Small => 0.92,
            TextSize::Normal => 1.0,
            TextSize::Large => 1.16,
        }
    }
}

choice!(
    /// The window's language.
    Language, English {
        /// English.
        English = "en", "English";
        /// German.
        German = "de", "Deutsch";
    }
);

choice!(
    /// How the apps are shown.
    Layout, List {
        /// One below the other, with all details.
        List = "list", "List";
        /// Side by side.
        Tiles = "tiles", "Tiles";
    }
);

choice!(
    /// How often the open hub looks for new builds; it always does so at its start.
    CheckEvery, SixHours {
        /// Every hour.
        Hour = "1h", "Every hour";
        /// Four times a day.
        SixHours = "6h", "Every 6 hours";
        /// Once a day.
        Day = "24h", "Once a day";
        /// Never again after the start.
        Start = "start", "Only at the start";
    }
);

impl CheckEvery {
    /// Seconds between two looks (`None` = only at the start).
    pub fn seconds(self) -> Option<f64> {
        match self {
            CheckEvery::Hour => Some(3600.0),
            CheckEvery::SixHours => Some(6.0 * 3600.0),
            CheckEvery::Day => Some(24.0 * 3600.0),
            CheckEvery::Start => None,
        }
    }
}

choice!(
    /// How many backups of a kind stay.
    Keep, Five {
        /// Three.
        Three = "3", "3";
        /// Five.
        Five = "5", "5";
        /// Ten.
        Ten = "10", "10";
    }
);

impl Keep {
    /// The number.
    pub fn count(self) -> usize {
        match self {
            Keep::Three => 3,
            Keep::Five => 5,
            Keep::Ten => 10,
        }
    }
}

/// The user's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prefs {
    /// The window's language.
    pub language: Language,
    /// Dark or light.
    pub mode: Mode,
    /// The colour of what stands out.
    pub accent: Accent,
    /// Size of the text.
    pub text: TextSize,
    /// How the apps are shown.
    pub layout: Layout,
    /// The system draws the title bar, not the hub.
    pub system_frame: bool,
    /// How often to look for new builds.
    pub check: CheckEvery,
    /// New builds are reported on the desktop.
    pub messages: bool,
    /// Apps that are not installed are listed too.
    pub available: bool,
    /// How many backups of a kind stay.
    pub keep: Keep,
    /// An app's settings and projects are backed up before it is updated.
    pub save_first: bool,
    /// The hub goes on without a window when its window is closed.
    pub background: bool,
    /// It starts with the computer, without a window.
    pub autostart: bool,
    /// Timesaver measures the open apps without a window.
    pub measure: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            language: Language::default(),
            mode: Mode::default(),
            accent: Accent::default(),
            text: TextSize::default(),
            layout: Layout::default(),
            system_frame: false,
            check: CheckEvery::default(),
            messages: true,
            available: true,
            keep: Keep::default(),
            save_first: false,
            background: false,
            autostart: false,
            measure: true,
        }
    }
}

impl Prefs {
    /// Reads them from the settings file; what is missing or makes no sense is as at first.
    pub(crate) fn parse(file: &Value) -> Self {
        let default = Prefs::default();
        let yes = |key: &str, default: bool| file[key].as_bool().unwrap_or(default);
        Prefs {
            language: choice(file, "language").unwrap_or_default(),
            // Hubs before build 12 knew only dark and light.
            mode: choice(file, "look").unwrap_or(match file["light"] == true {
                true => Mode::Light,
                false => Mode::Dark,
            }),
            accent: choice(file, "accent").unwrap_or_default(),
            text: choice(file, "text").unwrap_or_default(),
            layout: choice(file, "layout").unwrap_or_default(),
            system_frame: yes("system_frame", default.system_frame),
            check: choice(file, "check").unwrap_or_default(),
            messages: yes("messages", default.messages),
            available: yes("available", default.available),
            keep: choice(file, "keep_backups").unwrap_or_default(),
            save_first: yes("backup_before_update", default.save_first),
            background: yes("background", default.background),
            autostart: yes("autostart", default.autostart),
            // Build 18 wrote "measure": there it was off until somebody switched it on.
            measure: yes("measure_apps", default.measure),
        }
    }

    /// Writes them into the settings file.
    pub(crate) fn write(&self, file: &mut Map<String, Value>) {
        for (key, value) in [
            ("language", json!(self.language.key())),
            ("light", json!(self.mode == Mode::Light)),
            ("look", json!(self.mode.key())),
            ("accent", json!(self.accent.key())),
            ("text", json!(self.text.key())),
            ("layout", json!(self.layout.key())),
            ("system_frame", json!(self.system_frame)),
            ("check", json!(self.check.key())),
            ("messages", json!(self.messages)),
            ("available", json!(self.available)),
            ("keep_backups", json!(self.keep.key())),
            ("backup_before_update", json!(self.save_first)),
            ("background", json!(self.background)),
            ("autostart", json!(self.autostart)),
            ("measure_apps", json!(self.measure)),
        ] {
            file.insert(key.to_owned(), value);
        }
    }
}

/// The answer that `file` holds under `key`.
fn choice<C: Choice>(file: &Value, key: &str) -> Option<C> {
    C::from_key(file[key].as_str()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_different<C: Choice + std::fmt::Debug>() {
        for c in C::ALL {
            assert_eq!(C::from_key(c.key()), Some(*c));
            assert!(!c.label().is_empty());
        }
        assert_eq!(C::from_key("?"), None);
    }

    #[test]
    fn every_answer_is_found_again() {
        all_different::<Language>();
        all_different::<Mode>();
        all_different::<Accent>();
        all_different::<TextSize>();
        all_different::<Layout>();
        all_different::<CheckEvery>();
        all_different::<Keep>();
    }

    /// The other apps may read these from the hub's settings file (ARCHITECTURE, rule 28).
    #[test]
    fn what_other_apps_read_never_changes() {
        let mut file = Map::new();
        Prefs::default().write(&mut file);
        for (key, value) in [("look", "dark"), ("text", "normal"), ("language", "en")] {
            assert_eq!(file[key], value);
        }
        fn keys<C: Choice>() -> Vec<&'static str> {
            C::ALL.iter().map(|c| c.key()).collect()
        }
        assert_eq!(keys::<Mode>(), ["dark", "light", "system"]);
        assert_eq!(keys::<TextSize>(), ["small", "normal", "large"]);
        assert_eq!(keys::<Language>(), ["en", "de"]);
    }

    #[test]
    fn choices_survive_and_nonsense_counts_as_not_chosen() {
        let prefs = Prefs {
            language: Language::German,
            mode: Mode::System,
            accent: Accent::Red,
            text: TextSize::Large,
            layout: Layout::Tiles,
            system_frame: true,
            check: CheckEvery::Start,
            messages: false,
            available: false,
            keep: Keep::Ten,
            save_first: true,
            background: true,
            autostart: true,
            measure: false,
        };
        let mut file = Map::new();
        prefs.write(&mut file);
        assert_eq!(Prefs::parse(&Value::Object(file)), prefs);
        assert_eq!(
            Prefs::parse(&json!({"look": 3, "accent": "x", "messages": "no"})),
            Prefs::default()
        );
        assert!(Prefs::parse(&json!({"measure": false})).measure);
        let old = Prefs::parse(&json!({"light": true}));
        assert_eq!(old.mode, Mode::Light);
    }
}
