//! difflib.unified_diff(a, b, fromfile, tofile, lineterm="", n) for lists of lines.
use similar::{ChangeTag, TextDiff};

fn range(start: usize, stop: usize) -> String {
    let (mut begin, len) = (start + 1, stop - start);
    if len == 1 {
        return begin.to_string();
    }
    if len == 0 {
        begin -= 1;
    }
    format!("{begin},{len}")
}

pub fn unified_diff(a: &[&str], b: &[&str], from: &str, to: &str, n: usize) -> Vec<String> {
    let diff = TextDiff::from_slices(a, b);
    let mut out = Vec::new();
    for (i, group) in diff.grouped_ops(n).iter().enumerate() {
        if i == 0 {
            out.push(format!("--- {from}"));
            out.push(format!("+++ {to}"));
        }
        let (first, last) = (group.first().unwrap(), group.last().unwrap());
        out.push(format!(
            "@@ -{} +{} @@",
            range(first.old_range().start, last.old_range().end),
            range(first.new_range().start, last.new_range().end)
        ));
        for op in group {
            for change in diff.iter_changes(op) {
                let sign = match change.tag() {
                    ChangeTag::Equal => ' ',
                    ChangeTag::Delete => '-',
                    ChangeTag::Insert => '+',
                };
                out.push(format!("{sign}{}", change.value()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn like_difflib() {
        let a = ["a", "b", "c", "d"];
        let b = ["a", "B", "c", "d"];
        assert_eq!(unified_diff(&a, &b, "before", "after", 1),
                   vec!["--- before", "+++ after", "@@ -1,3 +1,3 @@", " a", "-b", "+B", " c"]);
        assert!(unified_diff(&a, &a, "x", "y", 1).is_empty());
    }
}
