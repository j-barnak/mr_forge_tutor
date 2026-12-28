//! The answer sheet: whatever the learner wrote is the answer. An optional
//! `## Confusions` heading splits off things they want pointers on.

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Sheet {
    pub answer: String,
    pub confusions: String,
}

/// Read the sheet. A heading inside a code fence is code, not structure.
pub fn parse(text: &str) -> Sheet {
    let mut sheet = Sheet::default();
    let (mut in_fence, mut confusions) = (false, false);
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
        }
        if !in_fence && line.trim().eq_ignore_ascii_case("## confusions") {
            confusions = true;
            continue;
        }
        let target = if confusions { &mut sheet.confusions } else { &mut sheet.answer };
        target.push_str(line);
        target.push('\n');
    }
    sheet.answer = sheet.answer.trim().to_string();
    sheet.confusions = sheet.confusions.trim().to_string();
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_sheet_is_the_answer() {
        let sheet = parse("A bus is a shared path.\n\n## My own heading\nmore\n");
        assert_eq!(sheet.answer, "A bus is a shared path.\n\n## My own heading\nmore");
        assert_eq!(sheet.confusions, "");
        assert_eq!(parse("  \n"), Sheet::default());
    }

    #[test]
    fn confusions_split_off_but_not_inside_code() {
        let sheet = parse("Shared path.\n```md\n## Confusions\n```\n\n## Confusions\nWhy three tiers?\n");
        assert_eq!(sheet.answer, "Shared path.\n```md\n## Confusions\n```");
        assert_eq!(sheet.confusions, "Why three tiers?");
    }
}
