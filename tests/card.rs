// SPDX-License-Identifier: MIT OR Apache-2.0
//! The hub card (`easyants-card.toml`) shows an excerpt of `examples/hello.rs`, which CI runs. This test keeps the card's line range on the code it
//! means (the site is built, a file is fetched from it, it stops), at most ten lines, so a later edit of the example cannot leave the card showing
//! the wrong lines. The README must also still point at that example.

fn root(path: &str) -> String {
    std::fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR")))
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .replace("\r\n", "\n")
}

#[test]
fn the_card_shows_the_running_example() {
    let card = root("easyants-card.toml");
    assert!(card.contains("example_path = \"examples/hello.rs\""));
    let range = card
        .lines()
        .find_map(|l| l.strip_prefix("example_lines = ["))
        .and_then(|l| l.strip_suffix(']'))
        .expect("the card has example_lines");
    let (first, last) = range.split_once(',').expect("two numbers");
    let (first, last): (usize, usize) =
        (first.trim().parse().unwrap(), last.trim().parse().unwrap());

    assert!(
        last - first < 10,
        "the hub shows at most 10 lines: {first}..={last}"
    );
    let example = root("examples/hello.rs");
    let lines: Vec<&str> = example.lines().collect();
    let shown = &lines[first - 1..last];
    assert!(
        shown[0].trim_start().starts_with("let site = Site::new("),
        "the card must start where the site is built, not at: {}",
        shown[0]
    );
    assert!(
        shown.last().unwrap().contains("site.shutdown()"),
        "the card must end where the site stops, not at: {}",
        shown.last().unwrap()
    );
    assert!(root("README.md").contains("examples/hello.rs"));
}

/// The README's pin is the crate's own `major.minor`, so a breaking release cannot leave the README telling readers to pin the old line.
#[test]
fn the_readme_pins_the_current_minor_version() {
    let version = env!("CARGO_PKG_VERSION");
    let mut parts = version.split('.');
    let (major, minor) = (parts.next().unwrap(), parts.next().unwrap());
    let pin = format!("webservant = \"{major}.{minor}\"");
    assert!(
        root("README.md").contains(&pin),
        "the README must tell readers to pin `{pin}` (the crate is {version})"
    );
}
