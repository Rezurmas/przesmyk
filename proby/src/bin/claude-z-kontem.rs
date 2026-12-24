//! Prawdziwe Claude Code, tylko konto jest udawane: ma adres, którego nie wolno wypuścić.

use std::process::{Command, exit};

fn main() {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    if a.first().is_some_and(|x| x == "auth") {
        println!(r#"{{"loggedIn":true,"email":"{}"}}"#, proby::ADRES_KONTA);
        return;
    }
    let koniec = Command::new(proby::claude()).args(a).status().expect("nie ma Claude Code");
    exit(koniec.code().unwrap_or(1));
}
