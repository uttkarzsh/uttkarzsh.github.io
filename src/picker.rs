//! Matching for the telescope picker: fuzzy for file names, plain text for grep.

/// Lowercase, a character at a time, so indices into the result are indices into `s`.
fn lower(s: &str) -> Vec<char> {
    s.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

/// Does `text` hold the characters of `query` in order? If so, a score (higher is better)
/// and the positions matched. Runs of characters, and matches at the start of a name or
/// word, score more; so does a shorter text. Each place the first character appears is
/// tried as a start, and the best kept, so `plnk` finds plonk.md and not the p of
/// projects/.
pub fn fuzzy(query: &str, text: &str) -> Option<(i32, Vec<usize>)> {
    let q: Vec<char> = lower(query)
        .into_iter()
        .filter(|c| !c.is_whitespace())
        .collect();
    if q.is_empty() {
        return Some((0, vec![]));
    }
    let t = lower(text);
    let name_at = text.rfind('/').map_or(0, |i| text[..=i].chars().count());
    let from = |start: usize| {
        let (mut score, mut marks) = (0, Vec::<usize>::new());
        for (i, c) in t.iter().enumerate().skip(start) {
            if marks.len() == q.len() {
                break;
            }
            if *c != q[marks.len()] {
                continue;
            }
            score += 1;
            if marks.last().is_some_and(|&p| p + 1 == i) {
                score += 5;
            }
            if i == 0 || matches!(t[i - 1], '/' | '.' | '-' | '_' | ' ') {
                score += 8;
            }
            if i >= name_at {
                score += 3;
            }
            marks.push(i);
        }
        (marks.len() == q.len()).then(|| (score * 100 - t.len() as i32, marks))
    };
    (0..t.len())
        .filter(|&i| t[i] == q[0])
        .filter_map(from)
        .max_by_key(|(score, _)| *score)
}

/// Every place `query` appears in `line`, in characters, not overlapping: ignoring case
/// unless the query has a capital in it, like smartcase.
pub fn matches(query: &str, line: &str) -> Vec<usize> {
    let smart = query.chars().any(char::is_uppercase);
    let (q, t): (Vec<char>, Vec<char>) = if smart {
        (query.chars().collect(), line.chars().collect())
    } else {
        (lower(query), lower(line))
    };
    let mut out = vec![];
    let mut i = 0;
    while !q.is_empty() && i + q.len() <= t.len() {
        if t[i..i + q.len()] == q[..] {
            out.push(i);
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Where `query` first appears in `line`.
pub fn find(query: &str, line: &str) -> Option<usize> {
    matches(query, line).first().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_ranks_names() {
        let best = |q: &str| {
            let files = [
                "README.md",
                "projects/rias.md",
                "projects/groth16.md",
                "projects/plonk.md",
            ];
            let mut hits: Vec<_> = files
                .iter()
                .filter_map(|f| fuzzy(q, f).map(|(s, _)| (s, *f)))
                .collect();
            hits.sort_by(|a, b| b.0.cmp(&a.0));
            hits.first().map(|h| h.1)
        };
        assert_eq!(best("rias"), Some("projects/rias.md"));
        assert_eq!(best("gro"), Some("projects/groth16.md"));
        assert_eq!(best("rdme"), Some("README.md"));
        assert_eq!(best("plnk"), Some("projects/plonk.md"));
        assert_eq!(best("zzz"), None);
        assert_eq!(fuzzy("ra", "rias").unwrap().1, [0, 2]);
    }

    #[test]
    fn find_is_smartcase() {
        assert_eq!(find("lua", "in redis Lua"), Some(9));
        assert_eq!(find("Lua", "in redis lua"), None);
        assert_eq!(find("é", "señor é"), Some(6));
        assert_eq!(matches("aa", "aaaa a"), [0, 2]);
    }
}
