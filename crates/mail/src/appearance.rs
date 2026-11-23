//! How the person sees an account: a name, a color and an icon.
//!
//! The choices are closed sets, so storage never holds a value the interface cannot draw.
//! The interface maps each key to a swatch and an icon; Rust owns the keys and the
//! defaults a new account starts with.
use std::fmt;

/// The longest account name, in characters.
pub const MAX_NAME_CHARS: usize = 40;

/// The kind of provider behind an account, for defaults only. Behavior never branches on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Google,
    Microsoft,
    Imap,
}

impl ProviderKind {
    /// Classifies a stored identity issuer. Anything that is not a known provider is IMAP.
    #[must_use]
    pub fn from_issuer(issuer: &str) -> Self {
        match issuer {
            "https://accounts.google.com" => Self::Google,
            "https://login.microsoftonline.com" => Self::Microsoft,
            _ => Self::Imap,
        }
    }

    /// The color a provider's accounts start with.
    #[must_use]
    pub fn brand_color(self) -> AccountColor {
        match self {
            Self::Google => AccountColor::Red,
            Self::Microsoft => AccountColor::Blue,
            Self::Imap => AccountColor::Green,
        }
    }
}

macro_rules! keyed_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $key:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            /// Every value, in the order the interface offers them.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The stored key. Changing one needs a migration.
            #[must_use]
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $key),+
                }
            }

            /// # Errors
            /// Returns [`AppearanceError::Unknown`] for a key this version does not define.
            pub fn parse(key: &str) -> Result<Self, AppearanceError> {
                match key {
                    $($key => Ok(Self::$variant),)+
                    _ => Err(AppearanceError::Unknown),
                }
            }
        }
    };
}

keyed_enum! {
    /// A swatch from a fixed palette tuned for light and dark themes.
    AccountColor {
        Red => "red",
        Blue => "blue",
        Green => "green",
        Orange => "orange",
        Purple => "purple",
        Teal => "teal",
        Pink => "pink",
        Yellow => "yellow",
        Indigo => "indigo",
        Gray => "gray",
    }
}

keyed_enum! {
    /// The provider's own logo, or one icon from a small curated set.
    AccountIcon {
        Provider => "provider",
        Briefcase => "briefcase",
        Home => "home",
        Heart => "heart",
        Star => "star",
        User => "user",
        Users => "users",
        Building => "building",
        Graduation => "graduation",
        Shopping => "shopping",
        Code => "code",
        Game => "game",
        Music => "music",
        Camera => "camera",
        Plane => "plane",
        Car => "car",
        Book => "book",
        Coffee => "coffee",
        Rocket => "rocket",
        Shield => "shield",
        Globe => "globe",
        Wallet => "wallet",
        Gift => "gift",
        Leaf => "leaf",
        Bolt => "bolt",
    }
}

/// Why an appearance was refused. No value is carried: names are the person's own text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceError {
    /// A color or icon key this version does not define.
    Unknown,
    /// Empty after trimming, too long, or containing control characters.
    NameInvalid,
}

impl fmt::Display for AppearanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unknown => "unknown account color or icon",
            Self::NameInvalid => "the account name is not valid",
        })
    }
}

impl std::error::Error for AppearanceError {}

/// An account's name, color and icon. The name is the person's own text: no `Debug` of it.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountAppearance {
    name: String,
    color: AccountColor,
    icon: AccountIcon,
}

impl fmt::Debug for AccountAppearance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountAppearance")
            .field("color", &self.color)
            .field("icon", &self.icon)
            .finish_non_exhaustive()
    }
}

impl AccountAppearance {
    /// Trims the name and checks it.
    ///
    /// # Errors
    /// Returns [`AppearanceError::NameInvalid`] for an empty name, one longer than
    /// [`MAX_NAME_CHARS`], or one with control characters.
    pub fn new(
        name: &str,
        color: AccountColor,
        icon: AccountIcon,
    ) -> Result<Self, AppearanceError> {
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > MAX_NAME_CHARS
            || name.chars().any(char::is_control)
        {
            return Err(AppearanceError::NameInvalid);
        }
        Ok(Self {
            name: name.to_owned(),
            color,
            icon,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn color(&self) -> AccountColor {
        self.color
    }

    #[must_use]
    pub fn icon(&self) -> AccountIcon {
        self.icon
    }
}

/// The appearance a newly connected account starts with.
///
/// The first account is "Personal" and the second "Work"; later ones are "Account N" for the
/// next free N. The color is the provider's, or the next swatch no other account uses when
/// the provider's is taken. The icon is the provider's logo. Never guesses from the address:
/// a `gmail.com` account can be a work account.
#[must_use]
pub fn default_appearance(
    provider: ProviderKind,
    taken: &[AccountAppearance],
) -> AccountAppearance {
    let name_taken = |candidate: &str| {
        taken
            .iter()
            .any(|other| other.name.to_lowercase() == candidate.to_lowercase())
    };
    let name = ["Personal", "Work"]
        .into_iter()
        .map(str::to_owned)
        .chain((3..).map(|number| format!("Account {number}")))
        .find(|candidate| !name_taken(candidate))
        .unwrap_or_else(|| "Account".to_owned());

    let color_taken = |color: AccountColor| taken.iter().any(|other| other.color == color);
    let brand = provider.brand_color();
    let color = if color_taken(brand) {
        AccountColor::ALL
            .iter()
            .copied()
            .find(|color| !color_taken(*color))
            .unwrap_or(brand)
    } else {
        brand
    };

    AccountAppearance {
        name,
        color,
        icon: AccountIcon::Provider,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn existing(name: &str, color: AccountColor) -> AccountAppearance {
        AccountAppearance::new(name, color, AccountIcon::Provider).expect("valid appearance")
    }

    #[test]
    fn every_key_round_trips() {
        for color in AccountColor::ALL {
            assert_eq!(AccountColor::parse(color.as_str()), Ok(*color));
        }
        for icon in AccountIcon::ALL {
            assert_eq!(AccountIcon::parse(icon.as_str()), Ok(*icon));
        }
        assert_eq!(AccountColor::parse("mauve"), Err(AppearanceError::Unknown));
        assert_eq!(AccountIcon::parse(""), Err(AppearanceError::Unknown));
    }

    #[test]
    fn names_are_trimmed_and_bounded() {
        let ok = AccountAppearance::new("  Home  ", AccountColor::Red, AccountIcon::Home);
        assert_eq!(ok.expect("valid").name(), "Home");
        for bad in ["", "   ", "tab\there", &"x".repeat(MAX_NAME_CHARS + 1)] {
            assert_eq!(
                AccountAppearance::new(bad, AccountColor::Red, AccountIcon::Home),
                Err(AppearanceError::NameInvalid)
            );
        }
        assert!(
            AccountAppearance::new(
                &"é".repeat(MAX_NAME_CHARS),
                AccountColor::Red,
                AccountIcon::Home
            )
            .is_ok()
        );
    }

    #[test]
    fn providers_start_with_their_brand_colors() {
        assert_eq!(
            default_appearance(ProviderKind::Google, &[]).color(),
            AccountColor::Red
        );
        assert_eq!(
            default_appearance(ProviderKind::Microsoft, &[]).color(),
            AccountColor::Blue
        );
        assert_eq!(
            default_appearance(ProviderKind::Imap, &[]).color(),
            AccountColor::Green
        );
        assert_eq!(
            ProviderKind::from_issuer("https://accounts.google.com"),
            ProviderKind::Google
        );
        assert_eq!(
            ProviderKind::from_issuer("imap.example.org"),
            ProviderKind::Imap
        );
    }

    #[test]
    fn names_follow_personal_then_work_then_numbers() {
        let mut taken = Vec::new();
        let mut names = Vec::new();
        for _ in 0..4 {
            let next = default_appearance(ProviderKind::Google, &taken);
            names.push(next.name().to_owned());
            taken.push(next);
        }
        assert_eq!(names, ["Personal", "Work", "Account 3", "Account 4"]);
    }

    #[test]
    fn a_taken_name_is_skipped_whatever_its_case() {
        let taken = [existing("work", AccountColor::Red)];
        assert_eq!(
            default_appearance(ProviderKind::Google, &taken).name(),
            "Personal"
        );
        let taken = [
            existing("PERSONAL", AccountColor::Red),
            existing("Work", AccountColor::Blue),
        ];
        assert_eq!(
            default_appearance(ProviderKind::Google, &taken).name(),
            "Account 3"
        );
    }

    #[test]
    fn a_second_account_of_one_provider_takes_the_next_free_swatch() {
        let first = default_appearance(ProviderKind::Google, &[]);
        assert_eq!(first.color(), AccountColor::Red);
        let second = default_appearance(ProviderKind::Google, std::slice::from_ref(&first));
        assert_eq!(second.color(), AccountColor::Blue);
        let third = default_appearance(ProviderKind::Google, &[first, second]);
        assert_eq!(third.color(), AccountColor::Green);
    }

    #[test]
    fn debug_output_leaves_out_the_name() {
        let appearance = existing("Secret Project", AccountColor::Red);
        assert!(!format!("{appearance:?}").contains("Secret"));
    }
}
