//! Which key types a character on the layout in use, for `computer_key`.
//!
//! enigo only looks up the key: it drops the Shift the layout needs, types a character that has
//! no key on every press and again on every release (Windows), and presses the A key for it on
//! macOS. So the native injectors ask the layout themselves; the rules are here, tested on every
//! OS.

/// How a character is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CharKey {
    /// The key with this platform key code, with Shift when `shift`.
    Key { code: u16, shift: bool },
    /// No single key types it: typed once as text.
    Text,
}

/// Windows. `scan` is what `VkKeyScanExW` says for `c` (the virtual key, and the shift state in
/// the high byte; negative without a key), `chord` whether Ctrl, Alt or the Windows key is held.
/// `None` when nothing sensible can be pressed.
#[cfg(any(test, target_os = "windows"))]
pub(super) fn windows_char_key(c: char, scan: i16, chord: bool) -> Option<CharKey> {
    if let Ok(scan) = u16::try_from(scan)
        && let (code, state @ (0 | 1)) = (scan & 0xff, scan >> 8)
    {
        // Where digits need Shift (French), shortcuts still name the digit key alone.
        let shift = state == 1 && !(chord && c.is_ascii_digit());
        return Some(CharKey::Key { code, shift });
    }
    // Not on the layout, or only with AltGr.
    if !chord {
        return Some(CharKey::Text);
    }
    // Shortcuts on a Cyrillic or Greek layout use the Latin virtual keys, which are the
    // upper-case ASCII codes.
    c.is_ascii_alphanumeric().then(|| CharKey::Key {
        code: c.to_ascii_uppercase() as u16,
        shift: false,
    })
}

/// The Shift bit of a macOS layout's modifier state.
#[cfg(any(test, target_os = "macos"))]
const MAC_SHIFT: u32 = 2;
/// The Command bit of a macOS layout's modifier state.
#[cfg(any(test, target_os = "macos"))]
const MAC_COMMAND: u32 = 1;

/// macOS. `on_layout` finds the key that types `c` in a modifier state, `command` is whether
/// Command is held, `chord` whether Command, Control or Option is. `None` when nothing sensible
/// can be pressed.
#[cfg(any(test, target_os = "macos"))]
pub(super) fn mac_char_key(
    c: char,
    command: bool,
    chord: bool,
    on_layout: impl Fn(u32) -> Option<u16>,
) -> Option<CharKey> {
    const PLAIN: [u32; 2] = [0, MAC_SHIFT];
    // Cyrillic, Greek, Hebrew and Arabic layouts have the Latin letters under Command.
    const COMMAND: [u32; 2] = [MAC_COMMAND, MAC_COMMAND | MAC_SHIFT];
    let states = match (command, chord) {
        (true, _) => [COMMAND, PLAIN].concat(),
        (false, true) => [PLAIN, COMMAND].concat(),
        (false, false) => PLAIN.to_vec(),
    };
    for state in states {
        if let Some(code) = on_layout(state) {
            let shift = state & MAC_SHIFT != 0;
            return Some(CharKey::Key { code, shift });
        }
    }
    if !chord {
        return Some(CharKey::Text);
    }
    ansi_key(c).map(|code| CharKey::Key { code, shift: false })
}

/// `kVK_ANSI_*`: where a US keyboard has an ASCII letter or digit.
#[cfg(any(test, target_os = "macos"))]
fn ansi_key(c: char) -> Option<u16> {
    // The key codes 0 to 46 in order; '.' where the key is not a letter or digit.
    const KEYS: &str = "asdfhgzxcv.bqweryt123465.97.80.ou.ip.lj.k....nm";
    c.is_ascii_alphanumeric()
        .then(|| KEYS.find(c.to_ascii_lowercase()))
        .flatten()
        .and_then(|i| u16::try_from(i).ok())
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod send {
    use std::cell::RefCell;

    use enigo::{Direction, Enigo, Key as E, Keyboard};

    use super::CharKey;
    use crate::platform::InputError;

    thread_local! {
        /// Characters held down now and the key code pressed for each, so the release goes to
        /// that key even when the layout or the window in front changed since.
        static PRESSED: RefCell<Vec<(char, u16)>> = const { RefCell::new(Vec::new()) };
    }

    /// Presses or releases the key that types `c`, as `resolve` finds it from the keys held and
    /// whether any of them is a modifier other than Shift. Shift is held only while the key
    /// goes down, so nothing but the key itself stays held.
    pub(in crate::platform) fn send_char(
        e: &mut Enigo,
        c: char,
        down: bool,
        resolve: impl FnOnce(&[E], bool) -> Option<CharKey>,
    ) -> Result<(), InputError> {
        let fail = |err: enigo::InputError| InputError::Platform(err.to_string());
        if !down {
            let code = PRESSED.with_borrow_mut(|p| {
                let i = p.iter().position(|(held, _)| *held == c)?;
                Some(p.remove(i).1)
            });
            // Typed as text, or never pressed: there is no key to release.
            return code.map_or(Ok(()), |code| {
                e.key(E::Other(code.into()), Direction::Release)
                    .map_err(fail)
            });
        }
        let (held, _) = e.held();
        #[cfg(target_os = "windows")]
        let alt = E::Alt;
        #[cfg(target_os = "macos")]
        let alt = E::Option;
        let chord = [E::Meta, E::Control, alt].iter().any(|k| held.contains(k));
        match resolve(&held, chord) {
            None => Err(InputError::Platform(format!(
                "the keyboard layout in use has no key for \"{c}\" that works with these modifiers"
            ))),
            Some(CharKey::Text) => e.text(c.encode_utf8(&mut [0; 4])).map_err(fail),
            Some(CharKey::Key { code, shift }) => {
                let shift = shift && !held.contains(&E::Shift);
                if shift {
                    e.key(E::Shift, Direction::Press).map_err(fail)?;
                }
                PRESSED.with_borrow_mut(|p| {
                    p.retain(|(held, _)| *held != c);
                    p.push((c, code));
                });
                let pressed = e.key(E::Other(code.into()), Direction::Press);
                if shift {
                    e.key(E::Shift, Direction::Release).map_err(fail)?;
                }
                pressed.map_err(fail)
            }
        }
    }
}
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(super) use send::send_char;

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: u16, shift: bool) -> Option<CharKey> {
        Some(CharKey::Key { code, shift })
    }

    #[test]
    fn windows_presses_the_shift_a_character_needs() {
        // US layout: '?' is Shift and VK_OEM_2, '/' is VK_OEM_2 alone.
        assert_eq!(windows_char_key('?', 0x01bf, false), key(0xbf, true));
        assert_eq!(windows_char_key('?', 0x01bf, true), key(0xbf, true));
        assert_eq!(windows_char_key('/', 0x00bf, false), key(0xbf, false));
        assert_eq!(windows_char_key('c', 0x0043, true), key(0x43, false));
        // French layout: '1' needs Shift, but Ctrl+1 is Ctrl and the digit key.
        assert_eq!(windows_char_key('1', 0x0131, false), key(0x31, true));
        assert_eq!(windows_char_key('1', 0x0131, true), key(0x31, false));
    }

    #[test]
    fn windows_types_what_the_layout_lacks_once_and_keeps_latin_shortcuts() {
        // No key on a US layout.
        assert_eq!(windows_char_key('é', -1, false), Some(CharKey::Text));
        assert_eq!(windows_char_key('é', -1, true), None);
        // A Russian layout has no Latin letters.
        assert_eq!(windows_char_key('c', -1, true), key(u16::from(b'C'), false));
        assert_eq!(windows_char_key('c', -1, false), Some(CharKey::Text));
        // German '@' is AltGr+Q: never the Q key alone.
        assert_eq!(windows_char_key('@', 0x0651, false), Some(CharKey::Text));
        assert_eq!(windows_char_key('@', 0x0651, true), None);
    }

    /// A US layout, as far as the tests need it.
    fn us(c: char) -> impl Fn(u32) -> Option<u16> {
        move |state| match (c, state) {
            ('c', 0 | 1) => Some(8),
            ('/', 0 | 1) | ('?', 2) => Some(44),
            _ => None,
        }
    }

    /// A Russian layout: Latin letters only under Command.
    fn russian(c: char) -> impl Fn(u32) -> Option<u16> {
        move |state| match (c, state) {
            ('с', 0) | ('c', 1) => Some(8),
            (',', 1) => Some(43),
            // Shift and the key that types a full stop.
            (',', 2) => Some(44),
            _ => None,
        }
    }

    #[test]
    fn macos_never_falls_back_to_the_a_key() {
        assert_eq!(mac_char_key('c', true, true, us('c')), key(8, false));
        assert_eq!(mac_char_key('?', false, false, us('?')), key(44, true));
        assert_eq!(mac_char_key('?', true, true, us('?')), key(44, true));
        assert_eq!(
            mac_char_key('é', false, false, us('é')),
            Some(CharKey::Text)
        );
        assert_eq!(mac_char_key('é', true, true, us('é')), None);

        // Cmd+C, Ctrl+C and Cmd+, on a Russian layout.
        assert_eq!(mac_char_key('c', true, true, russian('c')), key(8, false));
        assert_eq!(mac_char_key('c', false, true, russian('c')), key(8, false));
        assert_eq!(mac_char_key(',', true, true, russian(',')), key(43, false));
        // On its own it is typed, not pressed as the Russian letter on that key.
        assert_eq!(
            mac_char_key('c', false, false, russian('c')),
            Some(CharKey::Text)
        );
        // A layout with no Latin letters at all.
        assert_eq!(mac_char_key('v', true, true, |_| None), key(9, false));
        assert_eq!(mac_char_key('[', true, true, |_| None), None);
    }

    #[test]
    fn ansi_keys_match_the_macos_key_codes() {
        for (c, code) in [
            ('a', 0),
            ('v', 9),
            ('b', 11),
            ('q', 12),
            ('t', 17),
            ('1', 18),
            ('6', 22),
            ('5', 23),
            ('9', 25),
            ('7', 26),
            ('8', 28),
            ('0', 29),
            ('o', 31),
            ('u', 32),
            ('i', 34),
            ('p', 35),
            ('l', 37),
            ('j', 38),
            ('k', 40),
            ('n', 45),
            ('m', 46),
        ] {
            assert_eq!(ansi_key(c), Some(code), "{c}");
        }
        assert_eq!(ansi_key('M'), Some(46));
        assert_eq!(ansi_key('.'), None);
        assert!(('a'..='z').chain('0'..='9').all(|c| ansi_key(c).is_some()));
    }
}
