//! Fork: the plugin list's (`plugins.txt`) common mistakes are named in the log (nv-rs#1318;
//! docs/MODS.md, "Which plugins load", point 3).
//!
//! `Main::LoadPluginsFromFile` (`00872430`) opens the list in the game's Local AppData folder and
//! makes active each line the data handler's file list knows (`00462f40`, names compared without
//! case). A list it cannot open and a line it does not know are both passed over without a word:
//! the game starts with FalloutNV.esm and the `.nam` plugins only, or without the one plugin, and
//! the player is left guessing. Here each prints one line naming the file or the line and the
//! likely cause. Nothing the game does changes. The 0-byte data file line (nv-rs#1310) is the
//! model.

/// The line for a plugin list the game could not open (`path`, the game's own path).
pub fn unreadable_text(path: &[u8]) -> String {
    format!(
        "plugin list: {} could not be opened: only FalloutNV.esm and the plugins with a .nam \
         file load (off Windows the game's Local AppData folder is \
         $XDG_DATA_HOME/nv-rs/userdata/AppData/Local, or ~/.local/share/nv-rs/userdata/AppData/Local)",
        String::from_utf8_lossy(path)
    )
}

/// The likely reason a plugin list line (its line feed already cut off, as the game cuts it)
/// matched no plugin, from the line's bytes alone.
pub fn unmatched_reason(line: &[u8]) -> &'static str {
    let lower = line.to_ascii_lowercase();
    if line
        .last()
        .is_some_and(|&b| b == b' ' || b == b'\t' || b == b'\r')
    {
        "it ends in blanks or a carriage return, which the game keeps as part of the name"
    } else if line.first() == Some(&b'*') {
        "the leading '*' (later games' active mark) is part of the name in New Vegas"
    } else if !(lower.ends_with(b".esm") || lower.ends_with(b".esp")) {
        "only .esm and .esp files are plugins"
    } else {
        "no file of that name is in Data, or it is empty or of a newer format"
    }
}

/// The line for a plugin list line that matched no plugin.
pub fn unmatched_text(line: &[u8]) -> String {
    format!(
        "plugin list: the line {:?} names no plugin the game found, so nothing was activated for \
         it: {}",
        String::from_utf8_lossy(line),
        unmatched_reason(line)
    )
}

/// Prints `text` (and, in tests, keeps it for [`said`]).
pub fn say(text: String) {
    eprintln!("{text}");
    #[cfg(test)]
    SAID.with(|s| s.borrow_mut().push(text));
}

#[cfg(test)]
thread_local! {
    static SAID: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The lines [`say`] printed on this thread, taken.
#[cfg(test)]
pub fn said() -> Vec<String> {
    SAID.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mistake_gets_its_reason() {
        assert!(unmatched_reason(b"Mod.esp ").contains("blanks"));
        assert!(unmatched_reason(b"Mod.esp\r").contains("carriage return"));
        assert!(unmatched_reason(b"*Mod.esp").contains("'*'"));
        assert!(unmatched_reason(b"Mod.esl").contains("only .esm and .esp"));
        assert!(unmatched_reason(b"Mod.bsa").contains("only .esm and .esp"));
        assert!(unmatched_reason(b"Mod.ESP").contains("no file of that name"));
    }

    #[test]
    fn the_texts_name_the_line_and_the_file() {
        let text = unmatched_text(b"Mod.esp ");
        assert!(text.contains("\"Mod.esp \""), "{text}");
        let text = unreadable_text(b"%USERPROFILE%\\AppData\\Local\\FalloutNV\\plugins.txt");
        assert!(
            text.contains("FalloutNV\\plugins.txt could not be opened"),
            "{text}"
        );
        assert!(text.contains("only FalloutNV.esm"), "{text}");
    }
}
