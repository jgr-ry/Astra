//! The signed-in user's names, for «Hola de nuevo» (astra-core `welcome`
//! picks the one to greet with). Read on the PC, never sent anywhere.
//!
//! **Windows**: the account's first and display names from
//! `Windows.System.User` (`KnownUserProperties.FirstName` / `DisplayName`);
//! empty where Windows keeps them from apps (Settings › Privacy › Account
//! info) or for a local account without them. The sign-in name from the
//! `USERNAME` variable. **Elsewhere**: the sign-in name (`USER`) only.

/// The account's names: (first or display name, sign-in name), either empty.
/// Blocks briefly (Windows answers from its own records): off the UI thread.
pub fn names() -> (String, String) {
    let login = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default();
    (imp::display(), login)
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use windows::core::{IInspectable, Interface, HSTRING};
    use windows::Foundation::IPropertyValue;
    use windows::System::{KnownUserProperties, User};

    use crate::winrt::join_within;

    const LIMIT: Duration = Duration::from_secs(3);

    fn property(user: &User, name: &HSTRING) -> Option<String> {
        let value: IInspectable = user.GetPropertyAsync(name).and_then(|op| join_within(op, LIMIT)).ok()?;
        // A string comes boxed as a property value.
        let text = value
            .cast::<IPropertyValue>()
            .and_then(|v| v.GetString())
            .ok()?
            .to_string_lossy();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_string())
    }

    /// The first name, else the display name; empty when Windows says neither.
    pub fn display() -> String {
        let Ok(users) = User::FindAllAsync().and_then(|op| join_within(op, LIMIT)) else {
            return String::new();
        };
        let Ok(user) = users.GetAt(0) else { return String::new() };
        let first = KnownUserProperties::FirstName().ok().and_then(|k| property(&user, &k));
        first
            .or_else(|| KnownUserProperties::DisplayName().ok().and_then(|k| property(&user, &k)))
            .unwrap_or_default()
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn display() -> String {
        String::new()
    }
}
