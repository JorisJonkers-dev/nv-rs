//! `cargo run -q -p fork-tables -- game_ini`: prints a merged table (the build's own text), for
//! `scripts/game-ini-sections.sh` and for checking a conversion.
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("game_ini") => print!("{}", fork_tables::GAME_INI),
        Some("plain") => {
            for (k, l, t) in fork_tables::PLAIN {
                println!("{k}\t{l}\t{t}");
            }
        }
        _ => {
            eprintln!("usage: fork-tables game_ini|plain");
            std::process::exit(2);
        }
    }
}
