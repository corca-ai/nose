//! Which copies form a family, and what the family claims about them.

use nose_markdown::{detect, Family, Options};

const PARAGRAPH: &str = "Before you upgrade the cluster, take a full snapshot of the primary \
     database and keep it for a week. The upgrade rewrites every index in place, so a failed run \
     cannot be resumed without the original files.";

fn families<S: AsRef<str>>(sources: &[S]) -> Vec<Family> {
    let named = |(i, source): (usize, &S)| (format!("{i:03}.md"), source.as_ref().to_string());
    let docs = sources.iter().enumerate().map(named).collect::<Vec<_>>();
    detect(&docs, &Options::default())
}

/// The tier of the one family that holds both documents, if there is one.
fn tier(a: &str, b: &str) -> Option<String> {
    let mut found = families(&[a, b]);
    assert!(found.len() < 2, "{a:?}: {found:?}");
    found.pop().map(|family| family.tier)
}

/// Words that no other `seed` uses.
fn filler(seed: usize, words: usize) -> String {
    let word = |i: usize| {
        let mut n = (seed * 7919 + i + 1) * 2_654_435_761 % 4_294_967_291;
        let letter = |_| {
            let letter = char::from(b'a' + (n % 26) as u8);
            n /= 26;
            letter
        };
        (0..6).map(letter).collect::<String>()
    };
    (0..words).map(word).collect::<Vec<_>>().join(" ")
}

#[test]
fn more_copies_never_hide_a_family() {
    for copies in [2, 8, 9, 10, 12, 20, 40] {
        let near = (0..copies).map(|i| format!("# Upgrade\n\n{PARAGRAPH} Ticket {i}."));
        let found = families(&near.collect::<Vec<_>>());
        assert_eq!(found.len(), 1, "copies={copies}");
        assert_eq!(found[0].members.len(), copies);
        assert!(!found[0].exact);
    }
}

#[test]
fn a_section_is_found_inside_any_number_of_larger_ones() {
    let wrapped = PARAGRAPH.replace(". ", ".\n");
    for hosts in [1, 7, 12, 30] {
        for paragraph in [PARAGRAPH, &wrapped] {
            let host = |i| format!("# Host\n\n{}\n\n{paragraph}\n", filler(i, 60));
            let mut docs = (0..hosts).map(host).collect::<Vec<_>>();
            docs.push(paragraph.to_string());
            let found = families(&docs);
            assert_eq!(found.len(), 1, "hosts={hosts} {paragraph:?}");
            assert_eq!(found[0].members.len(), hosts + 1);
        }
    }
}

#[test]
fn unrelated_sections_stay_apart_in_a_crowd() {
    let docs = (0..60).map(|i| format!("# Part\n\n{}", filler(i, 50)));
    assert!(families(&docs.collect::<Vec<_>>()).is_empty());
}

#[test]
fn code_markers_do_not_hide_the_prose_around_them() {
    for code in [
        "```sh\n# install deps\nmake\n```",
        "~~~sh\n# install deps\nmake\n~~~",
        "````md\n```sh\nmake\n```\n````",
        "Use ``a ` b`` here.",
        "It is 5` long.",
    ] {
        let copy = |edit: &str| format!("# Upgrade\n\n{code}\n\n{PARAGRAPH}\n\n{code}\n\n{edit}\n");
        let (a, b) = (copy("Ask the team."), copy("Ask the owners."));
        let found = families(&[a, b]);
        assert_eq!(found.len(), 1, "{code:?}: {found:?}");
        let headings = found[0].members.iter().map(|m| m.heading.as_deref());
        assert!(headings.eq([Some("Upgrade"); 2]), "{code:?}: {found:?}");
    }
}

#[test]
fn the_mix_of_scripts_does_not_hide_a_copy() {
    let hangul =
        "서버를 업그레이드하기 전에 데이터베이스 전체 백업을 만들고 일주일 동안 보관하세요.";
    let latin = "Run the migration first and then check the logs of every worker in the pool for \
         errors that mention a missing index or a slow query";
    let words = latin.split(' ').collect::<Vec<_>>();
    // One of these steps crosses any threshold on the share of either script.
    for taken in 5..words.len() {
        let a = format!("# 안내\n\n{hangul} {}", words[..taken - 4].join(" "));
        let b = format!("# 안내\n\n{hangul} {}", words[..taken].join(" "));
        assert!(tier(&a, &b).is_some(), "taken={taken}");
    }
}

#[test]
fn exact_means_the_same_text_code_and_links() {
    let section = |detail: &str| format!("# Upgrade\n\n{PARAGRAPH}\n\n{detail}\n");
    for (a, b) in [
        ("Run `rm -rf /srv/cache`.", "Run `systemctl stop db`."),
        ("Run\n\n```sh\nmake a\n```", "Run\n\n```sh\nmake b\n```"),
        (
            "Run\n\n~~~py\nif a:\n  b\nc\n~~~",
            "Run\n\n~~~py\nif a:\n  b\n  c\n~~~",
        ),
        ("See [the guide](a.md).", "See [the guide](b.md)."),
        ("![shot](a.png)", "![shot](b.png)"),
        ("Ask Polish users.", "Ask polish users."),
    ] {
        let tier = tier(&section(a), &section(b));
        assert_eq!(tier.as_deref(), Some("near-high"), "{a:?} / {b:?}");
    }
    for (a, b) in [
        ("- **one** `x`\n- two", "* __one__ `x`\n* two"),
        ("one two\nthree", "one\ntwo three"),
        (
            "| a | b |\n|---|---|\n| c | d |",
            "| a  | b |\n| --- | - |\n| c  | d |",
        ),
        (
            "- a\n\n  ```sh\n  make\n  ```",
            "- a\n\n   ```sh\n   make\n   ```",
        ),
    ] {
        let tier = tier(&section(a), &section(b));
        assert_eq!(tier.as_deref(), Some("exact"), "{a:?} / {b:?}");
    }
}

#[test]
fn encoding_of_the_file_does_not_count() {
    let table = format!("{PARAGRAPH}\n\n| a | b |\n|---|---|\n| c | d |\n");
    let section = format!("# Upgrade\n\n{table}");
    for source in [&table, &section] {
        for copy in [format!("\u{feff}{source}"), source.replace('\n', "\r\n")] {
            assert_eq!(tier(source, &copy).as_deref(), Some("exact"), "{copy:?}");
        }
    }
}

#[test]
fn removable_lines_do_not_exceed_what_is_shared() {
    let wrapped = PARAGRAPH.replace(". ", ".\n");
    let long = (0..100).map(|i| filler(i, 6)).collect::<Vec<_>>();
    let host = format!("# Host\n\n{}\n\n{wrapped}\n", long.join("\n"));
    let found = families(&[wrapped.clone(), host]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].removable as usize, wrapped.lines().count());
}

#[test]
fn passages_of_one_large_section_do_not_chain() {
    // Two sections each quote their own line of a third one, and one of them has a twin.
    let (first, second) = (filler(1, 14), filler(2, 14));
    let large = format!("# All\n\n{}\n\n{first}\n\n{second}\n", filler(3, 60));
    let small = |line: &str| format!("# Part\n\n{line}\n");
    let found = families(&[large.clone(), small(&first), small(&second)]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].members.len(), 2);

    let found = families(&[large, small(&first), small(&first), small(&second)]);
    let twins = found.iter().find(|family| family.exact).expect("the twins");
    assert_eq!(twins.members.len(), 2);
    assert!(found.iter().all(|family| family.members.len() == 2));
}

#[test]
fn one_shared_list_entry_is_no_copy() {
    for marker in ["-", "*", "3."] {
        let entry = format!("{marker} {}", filler(1, 14));
        let changes = format!("# Client\n\n{entry}\n");
        let more = format!("# Server\n\n{marker} {}\n{entry}\n", filler(2, 60));
        assert!(families(&[changes, more]).is_empty(), "{marker}");
    }
}

#[test]
fn identical_changelog_sections_keep_their_own_family() {
    let fix = "- Fix logic on [release lock key if cancelled](https://x.test/pull/10153) in `clientv3/concurrency` package.";
    let same = format!("### client v3\n\n{fix}\n");
    let longer = format!(
        "### Package `clientv3`\n\n- {}\n{fix}\n- {}\n",
        filler(1, 30),
        filler(2, 30)
    );
    let found = families(&[same.clone(), longer, same]);
    let exact = found.iter().filter(|family| family.exact);
    assert_eq!(
        exact.map(|family| family.members.len()).collect::<Vec<_>>(),
        [2]
    );
}
