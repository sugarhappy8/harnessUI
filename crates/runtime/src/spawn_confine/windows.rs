//! The Windows side of the confinement layer. Commands are not confined on Windows yet (an
//! AppContainer is E3.5's work), so it only says so: a confined spec is refused by the
//! rewrite step and [`super::confinement_available`] answers
//! [`Unavailable::NotOnThisSystem`].

use super::Unavailable;

/// Whether commands can be confined on this system: not yet on Windows.
pub(crate) fn available() -> Result<(), Unavailable> {
    Err(Unavailable::NotOnThisSystem)
}
