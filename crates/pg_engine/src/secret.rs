use std::fmt;

/// A password or private key. It has no `Display` or `Serialize`, and `Debug` hides the value, so it
/// cannot leak through logs, error pages or props by accident.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Replaces the secret wherever a message echoes it, in case a server error repeats it.
    pub fn redact(&self, message: &str) -> String {
        if self.0.is_empty() {
            return message.to_owned();
        }

        message.replace(&self.0, "***")
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(***)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_prints_the_value() {
        let secret = Secret::new("hunter2");

        assert_eq!(format!("{secret:?}"), "Secret(***)");
        assert_eq!(format!("{:?}", Some(&secret)), "Some(Secret(***))");
    }

    #[test]
    fn redact_replaces_every_occurrence() {
        let secret = Secret::new("hunter2");

        assert_eq!(secret.redact("bad hunter2 for hunter2"), "bad *** for ***");
    }

    #[test]
    fn redact_leaves_messages_alone_when_the_secret_is_empty() {
        assert_eq!(Secret::default().redact("unchanged"), "unchanged");
    }
}
