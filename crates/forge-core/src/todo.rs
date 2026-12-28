//! The to-do list: one line per item, `- [ ] to do` or `- [x] done`, in a file of
//! its own that syncs with everything else. Whatever else is written in the file
//! (headings, notes) is left exactly as it is.

/// The file's name in the study folder.
pub const NAME: &str = "TODO.md";

/// An item line: whether it is done, and its words.
#[must_use]
pub fn item(line: &str) -> Option<(bool, &str)> {
    let rest = line.trim_start().strip_prefix("- [")?;
    let (mark, words) = rest.split_once(']')?;
    match mark {
        " " | "" => Some((false, words.trim())),
        "x" | "X" => Some((true, words.trim())),
        _ => None,
    }
}

/// How many items are open and how many done.
#[must_use]
pub fn counts(text: &str) -> (usize, usize) {
    text.lines().filter_map(item).fold((0, 0), |(open, done), (is_done, _)| if is_done { (open, done + 1) } else { (open + 1, done) })
}

/// The list with one more open item at the end. Line breaks in the words become spaces;
/// nothing already there changes.
#[must_use]
pub fn add(text: &str, words: &str) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return text.to_string();
    }
    let mut out = text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("- [ ] ");
    out.push_str(&words);
    out.push('\n');
    out
}

/// The list with the item on that line (counted from 1) ticked or unticked. A line that
/// is not an item becomes an open one. Nothing else changes.
#[must_use]
pub fn toggle(text: &str, line: usize) -> String {
    let mut out: Vec<String> = text.split('\n').map(str::to_string).collect();
    let Some(target) = line.checked_sub(1).and_then(|i| out.get_mut(i)) else { return text.to_string() };
    let indent = target.len() - target.trim_start().len();
    let (pad, body) = target.split_at(indent);
    let new = match item(body) {
        Some((done, _)) => {
            let after = body.split_once(']').map_or("", |(_, rest)| rest);
            format!("{pad}- [{}]{after}", if done { " " } else { "x" })
        }
        None if body.trim().is_empty() => return text.to_string(),
        None => format!("{pad}- [ ] {}", body.strip_prefix("- ").unwrap_or(body)),
    };
    *target = new;
    out.join("\n")
}

/// Two lists that were changed on two computers, as one: every line of this one in its
/// order, then the other's lines that are not here. An item ticked on either is ticked.
#[must_use]
pub fn merge(ours: &str, theirs: &str) -> String {
    // The same words ticked anywhere, on either computer, are done.
    let done_there: std::collections::BTreeSet<&str> = theirs.lines().chain(ours.lines()).filter_map(item).filter(|(done, _)| *done).map(|(_, words)| words).collect();
    let mut have: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for line in ours.lines() {
        match item(line) {
            Some((false, words)) if done_there.contains(words) => out.push(line.replacen("[ ]", "[x]", 1).replacen("[]", "[x]", 1)),
            _ => out.push(line.to_string()),
        }
        have.insert(item(line).map_or_else(|| line.trim().to_string(), |(_, words)| format!("\u{1}{words}")));
    }
    for line in theirs.lines() {
        let key = item(line).map_or_else(|| line.trim().to_string(), |(_, words)| format!("\u{1}{words}"));
        if !line.trim().is_empty() && have.insert(key) {
            // Written twice there, once ticked: it arrives ticked.
            out.push(match item(line) {
                Some((false, words)) if done_there.contains(words) => line.replacen("[ ]", "[x]", 1).replacen("[]", "[x]", 1),
                _ => line.to_string(),
            });
        }
    }
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn adds_ticks_and_counts() {
        let list = add(&add("# This week\n", "read  chapter 5"), "write\ntopics");
        assert_eq!(list, "# This week\n- [ ] read chapter 5\n- [ ] write topics\n");
        assert_eq!(counts(&list), (2, 0));
        let ticked = toggle(&list, 2);
        assert_eq!(ticked, "# This week\n- [x] read chapter 5\n- [ ] write topics\n");
        assert_eq!(counts(&ticked), (1, 1));
        assert_eq!(toggle(&ticked, 2), list);
        // A plain line or a bullet becomes an item; an empty line and a line that is not there change nothing.
        assert_eq!(toggle("call the library\n  - buy paper", 1), "- [ ] call the library\n  - buy paper");
        assert_eq!(toggle("call the library\n  - buy paper", 2), "call the library\n  - [ ] buy paper");
        assert_eq!(toggle("a\n\nb", 2), "a\n\nb");
        assert_eq!(toggle("a", 9), "a");
        assert_eq!(add("x", "  "), "x");
    }

    #[test]
    fn two_computers_lists_become_one() {
        let ours = "# List\n- [ ] read ch 5\n- [x] write topics\n- [ ] only here\n";
        let theirs = "# List\n- [x] read ch 5\n- [ ] write topics\n- [ ] only there\n";
        assert_eq!(merge(ours, theirs), "# List\n- [x] read ch 5\n- [x] write topics\n- [ ] only here\n- [ ] only there\n");
    }

    fn line() -> impl Strategy<Value = String> {
        prop_oneof![
            "- \\[[ x]\\] [a-z0-9 é日]{1,12}",
            "[ ]{0,4}- \\[[ xX]\\] [a-z]{1,8}",
            "# [a-z ]{1,10}",
            "[a-z \\[\\]-]{0,12}",
            Just(String::new()),
        ]
    }

    proptest! {
        /// Adding an item keeps every line there was, in order, and adds exactly one open item.
        #[test]
        fn adding_never_touches_what_is_there(lines in proptest::collection::vec(line(), 0..12), words in "[a-zA-Z0-9 \\n\\t]{0,30}", end in any::<bool>()) {
            let text = lines.join("\n") + if end { "\n" } else { "" };
            let new = add(&text, &words);
            prop_assert!(new.starts_with(&text));
            if words.trim().is_empty() {
                prop_assert_eq!(&new, &text);
            } else {
                prop_assert_eq!(counts(&new), (counts(&text).0 + 1, counts(&text).1));
                prop_assert!(new.ends_with('\n') && item(new.lines().last().unwrap()).is_some());
            }
        }

        /// Ticking changes one line and no other; ticking an item twice puts it back as it was.
        #[test]
        fn ticking_changes_one_line_and_undoes_itself(lines in proptest::collection::vec(line(), 1..12), at in 0usize..14) {
            let text = lines.join("\n");
            let new = toggle(&text, at + 1);
            let (old_lines, new_lines): (Vec<&str>, Vec<&str>) = (text.split('\n').collect(), new.split('\n').collect());
            prop_assert_eq!(old_lines.len(), new_lines.len());
            for (i, (a, b)) in old_lines.iter().zip(&new_lines).enumerate() {
                if i != at { prop_assert_eq!(a, b); }
            }
            if let Some(Some((done, words))) = old_lines.get(at).map(|l| item(l)) {
                prop_assert_eq!(item(new_lines[at]), Some((!done, words)));
                let back = toggle(&new, at + 1);
                prop_assert_eq!(item(back.split('\n').nth(at).unwrap()), Some((done, words)));
            }
        }

        /// Merging loses no item from either list, never unticks one, and merging again changes nothing.
        #[test]
        fn merging_keeps_every_item_of_both(a in proptest::collection::vec(line(), 0..10), b in proptest::collection::vec(line(), 0..10)) {
            let (ours, theirs) = (a.join("\n"), b.join("\n"));
            let merged = merge(&ours, &theirs);
            let items = |t: &str| t.lines().filter_map(item).map(|(d, w)| (w.to_string(), d)).collect::<Vec<_>>();
            let got = items(&merged);
            for (words, done) in items(&ours).into_iter().chain(items(&theirs)) {
                prop_assert!(got.iter().any(|(w, d)| *w == words && (*d || !done)), "{words} (done: {done}) is missing from {merged:?}");
            }
            for l in ours.lines().chain(theirs.lines()).filter(|l| item(l).is_none() && !l.trim().is_empty()) {
                prop_assert!(merged.lines().any(|m| m.trim() == l.trim()));
            }
            prop_assert_eq!(&merge(&merged, &theirs), &merged);
            prop_assert_eq!(merge(&merged, &ours), merged);
        }
    }
}
