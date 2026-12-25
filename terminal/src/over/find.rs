//! Which rows match what was typed.
use super::Row;
use omarchycode::fuzzy;

/// The rows that match, best first, as places in `rows`. A match in the name
/// comes before one in the words beside it. Slips of the finger are looked for
/// only when nothing holds the words as typed.
pub fn order(rows: &[Row], find: &str) -> Vec<usize> {
    let words = fuzzy::words(find);
    if words.is_empty() {
        return (0..rows.len()).collect();
    }
    let found = rows.iter().enumerate().filter_map(|(at, row)| {
        let label = row.label.to_lowercase();
        let all = format!("{label} {} {}", row.group, row.detail).to_lowercase();
        let far = fuzzy::distance(&words, &label);
        let far = far.or_else(|| Some(fuzzy::distance(&words, &all)?.saturating_add(3)))?;
        let typed = words.iter().all(|word| all.contains(word));
        Some((typed, (far, at)))
    });
    let mut found: Vec<_> = found.collect();
    if found.iter().any(|(typed, _)| *typed) {
        found.retain(|(typed, _)| *typed);
    }
    fuzzy::rank(found.into_iter().map(|(_, row)| row))
}
