//! Bounded optimal string alignment distance (restricted Damerau–Levenshtein), computed only
//! inside the diagonal band `|i - j| ≤ k` with early exit (research.md R-08).

/// The OSA distance between `a` and `b` if it is at most `k`; `None` otherwise.
pub fn osa_within(a: &[char], b: &[char], k: usize) -> Option<usize> {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > k {
        return None;
    }
    if n == 0 || m == 0 {
        return Some(n.max(m));
    }
    let inf = k + 1;
    // Rows i-2, i-1 and i of the dynamic programming table.
    let mut before: Vec<usize> = vec![inf; m + 1];
    let mut prev: Vec<usize> = (0..=m).map(|j| j.min(inf)).collect();
    let mut cur: Vec<usize> = vec![inf; m + 1];
    for i in 1..=n {
        cur.fill(inf);
        cur[0] = i.min(inf);
        let lo = i.saturating_sub(k).max(1);
        let hi = (i + k).min(m);
        let mut row_min = cur[0];
        for j in lo..=hi {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut value = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                value = value.min(before[j - 2] + 1);
            }
            cur[j] = value.min(inf);
            row_min = row_min.min(cur[j]);
        }
        if row_min > k {
            return None;
        }
        std::mem::swap(&mut before, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    let distance = prev[m];
    (distance <= k).then_some(distance)
}
