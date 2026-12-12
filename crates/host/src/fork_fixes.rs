//! Fork-owned: the fork's entries of [`FIXES`](super::FIXES), kept out of upstream's list so the
//! two never meet in one place (docs/fork/DIVERGENCE.md, "Fork rows of upstream tables"; AGENTS.md,
//! "Where new entries go"). `fixes.rs` takes them through one hook: `FIXES` is upstream's list with
//! these merged in at compile time ([`merged`]).
//!
//! A line is `(NAME, FIX)`: the fix goes right after the fix whose `name` is NAME (after the fork's
//! fixes already put there, in this list's order). NAME may be a fork fix of this list. Keep the
//! lines sorted; `scripts/fork/move_entries.py` writes them for a branch that added to `FIXES`. A new
//! fix is best a module of its own (`crate::cell_entry_wait::FIX`), so only its line is here.

use super::*;

/// The fork's own rows, each a fix and its install (`fixes.rs` re-exports them).
#[path = "fork_fix_rows.rs"]
pub mod rows;

/// The fork's fixes: (the name of the fix each follows, the fix).
pub const PLACED: &[(&str, Fix)] = &[
    (ACTOR_CAUSE_WITNESSES.name, RADIO_LENGTHS),
    (JG_EDITOR_IDS.name, MCM),
    (JG_EDITOR_IDS.name, STEWIE),
    (JG_INSTALLED.name, KNVSE_INSTALLED),
    (TEXTURE_READ_FIRST.name, PART_LOCK_BEFORE_FACE_GEN),
    (VATS_LAG.name, ACTOR_CAUSE_WITNESSES),
    (crate::cell_entry_wait::FIX.name, SCRIPTS_AFTER_AI_TASKS),
    (crate::cell_offsets::FIX.name, VATS_LAG),
    (crate::half_loaded_move::FIX.name, crate::thread_races::FIX),
];

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

fn nothing(_: &mut Engine) {}

const NONE: Fix = Fix {
    name: "",
    env: "",
    addresses: &[],
    summary: "",
    install: nothing,
};

const fn copy(f: &Fix) -> Fix {
    Fix {
        name: f.name,
        env: f.env,
        addresses: f.addresses,
        summary: f.summary,
        install: f.install,
    }
}

/// `upstream` with [`PLACED`] merged in (`N`: both lengths together). Stops the build when a line
/// names a fix that is in neither list.
pub const fn merged<const N: usize>(upstream: &[Fix]) -> [Fix; N] {
    let u = upstream.len();
    assert!(
        N == u + PLACED.len(),
        "N is upstream's fixes and the fork's"
    );
    // order[i]: an index of `upstream`, or `u` + an index of PLACED; put[i]: placed here.
    let mut order = [0usize; N];
    let mut put = [false; N];
    let mut done = [false; N];
    let mut len = 0;
    while len < u {
        order[len] = len;
        len += 1;
    }
    let mut left = PLACED.len();
    while left > 0 {
        let mut moved = false;
        let mut p = 0;
        while p < PLACED.len() {
            if !done[p] {
                let mut at = N;
                let mut i = 0;
                while i < len {
                    let name = if order[i] < u {
                        upstream[order[i]].name
                    } else {
                        PLACED[order[i] - u].1.name
                    };
                    if same(name, PLACED[p].0) {
                        at = i;
                        break;
                    }
                    i += 1;
                }
                if at < N {
                    let mut j = at + 1;
                    while j < len && put[j] {
                        j += 1;
                    }
                    let mut k = len;
                    while k > j {
                        order[k] = order[k - 1];
                        put[k] = put[k - 1];
                        k -= 1;
                    }
                    order[j] = u + p;
                    put[j] = true;
                    len += 1;
                    done[p] = true;
                    left -= 1;
                    moved = true;
                }
            }
            p += 1;
        }
        assert!(moved, "a fork fix follows a fix that is in neither list");
    }
    let mut out = [NONE; N];
    let mut i = 0;
    while i < N {
        out[i] = if order[i] < u {
            copy(&upstream[order[i]])
        } else {
            copy(&PLACED[order[i] - u].1)
        };
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every fork fix is in FIXES once, after the fix it names (or after fork fixes put there
    /// before it), and upstream's fixes keep their order.
    #[test]
    fn the_fork_fixes_follow_the_fix_they_name() {
        let names: Vec<&str> = FIXES.iter().map(|f| f.name).collect();
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "fix names are unique: {names:?}");
        for (after, fix) in PLACED {
            let at = names.iter().position(|n| n == after).unwrap();
            let me = names.iter().position(|n| *n == fix.name).unwrap();
            assert!(me > at, "{} after {after}", fix.name);
            for between in &names[at + 1..me] {
                assert!(PLACED.iter().any(|(_, f)| f.name == *between), "{between}");
            }
        }
        let upstream: Vec<&str> = UPSTREAM_FIXES.iter().map(|f| f.name).collect();
        let kept: Vec<&str> = names.into_iter().filter(|n| upstream.contains(n)).collect();
        assert_eq!(kept, upstream);
    }
}
