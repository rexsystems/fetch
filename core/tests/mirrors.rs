//! What Fetch may bring here itself, and which versions it takes.
use fetch_core::mirrors::*;

#[test]
fn only_open_licenses() {
    for ok in ["MIT", "GPL-3.0-only", "GPL-3.0-or-later", "LGPL-3.0-or-later", "Apache-2.0", "EPL-2.0", "BSD-3-Clause"] { assert!(may_share(ok), "{ok}") }
    for no in ["ARR", "CC-BY-NC-4.0", "", "LicenseRef-All-Rights-Reserved", "Whatever"] { assert!(!may_share(no), "{no}") }
}

#[test]
fn reads_links() {
    assert_eq!(source("https://modrinth.com/plugin/LuckPerms/versions?x=1").unwrap(), ("modrinth", "luckperms".into()));
    assert_eq!(source(" github.com/MilkBowl/Vault/ ").unwrap(), ("github", "MilkBowl/Vault".into()));
    for no in ["https://modrinth.com/plugin", "https://modrinth.com/plugin/a%2Fb", "https://evil.com/modrinth.com/plugin/x", "https://github.com/onlyone", "luckperms", ""] { assert!(source(no).is_err(), "{no}") }
    for (s, r) in POPULAR { let link = if *s == "github" { format!("https://github.com/{r}") } else { format!("https://modrinth.com/plugin/{r}") }; assert_eq!(source(&link).unwrap(), (*s, r.to_string())) }
}

#[test]
fn takes_the_newest_for_each_loader() {
    // The way LuckPerms does it: a file for every loader, and the newest ones first.
    let l = [("release", vec!["velocity"]), ("release", vec!["bungeecord", "waterfall"]), ("beta", vec!["paper"]), ("release", vec!["bukkit", "paper"]), ("release", vec!["velocity"]), ("release", vec![])];
    assert_eq!(newest(&l), [3, 1, 0], "oldest first, so the newest ends on top");
    assert_eq!(newest(&[("beta", vec!["paper"]), ("alpha", vec!["paper"])]), [0], "without a release, whatever there is");
    assert!(newest(&[]).is_empty());
}

#[test]
fn the_code_has_to_be_there_whole() {
    let code = "fetch-claim-0123456789abcdef01234567";
    assert!(proves(&format!("hello\n{code}\r\n"), code));
    assert!(!proves(&code[..30], code) && !proves(&format!("{code}8"), code) && !proves("", "") && !proves("a", "a"));
    assert_eq!(number("v5.5.95 (bukkit)"), "v5.5.95--bukkit-");
}
