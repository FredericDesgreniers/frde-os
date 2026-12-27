//! Apps that come with the system. Once installed, one is like any other app:
//! its code is in the log, and an agent can change it.

pub(crate) struct Ready {
    pub name: &'static str,
    /// For whoever decides whether to install it.
    pub about: &'static str,
    pub code: &'static str,
}

pub(crate) const LIBRARY: &[Ready] = &[
    Ready {
        name: "Calendar",
        about: "the person's Google Calendar for the next 30 days, read only",
        code: include_str!("calendar.js"),
    },
    Ready {
        name: "Mail",
        about: "the person's Gmail: the inbox, search and reading, read only",
        code: include_str!("mail.js"),
    },
];
