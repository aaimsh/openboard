//! Order keys. A move or create gets a key between its neighbours, so it touches one row. Keys are
//! base-62 digits (`0-9A-Za-z`), which sort bytewise (`COLLATE "C"`), and never end in `0`, so there
//! is always room between two of them.
use uuid::Uuid;

use crate::error::Invalid;

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

fn digit(c: u8) -> Option<usize> {
    DIGITS.iter().position(|d| *d == c)
}

pub fn is_valid(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|c| digit(c).is_some()) && !key.ends_with('0')
}

/// A key after `lower` and before `upper`. `None` means the start or end of the list.
pub fn key_between(lower: Option<&str>, upper: Option<&str>) -> Result<String, Invalid> {
    for key in [lower, upper].into_iter().flatten() {
        if !is_valid(key) {
            return Err(Invalid::new(format!("'{key}' is not an order key.")));
        }
    }
    let a = lower.unwrap_or("");
    if let Some(b) = upper
        && a >= b
    {
        return Err(Invalid::new("The item before must come before the item after."));
    }
    let key = midpoint(a.as_bytes(), upper.map(str::as_bytes));
    Ok(String::from_utf8(key).expect("digits are ASCII"))
}

fn midpoint(a: &[u8], b: Option<&[u8]>) -> Vec<u8> {
    if let Some(b) = b {
        // Shared prefix, reading a missing digit of `a` as 0.
        let mut n = 0;
        while n < b.len() && a.get(n).copied().unwrap_or(b'0') == b[n] {
            n += 1;
        }
        if n > 0 {
            let mut out = b[..n].to_vec();
            out.extend(midpoint(a.get(n..).unwrap_or(&[]), Some(&b[n..])));
            return out;
        }
    }
    let da = a.first().and_then(|c| digit(*c)).unwrap_or(0);
    let db = b.and_then(|b| b.first()).and_then(|c| digit(*c)).unwrap_or(DIGITS.len());
    if db - da > 1 {
        vec![DIGITS[(da + db) / 2]]
    } else if let Some(b) = b
        && b.len() > 1
    {
        vec![b[0]]
    } else {
        let mut out = vec![DIGITS[da]];
        out.extend(midpoint(a.get(1..).unwrap_or(&[]), None));
        out
    }
}

/// Where an item goes in an ordered list (`list` excludes the item itself): right after `after`,
/// or right before `before`, or at the top or bottom. The anchors come from what the client saw;
/// "after X" wins over "before Y" and is taken against the list as it is now, so a stale view
/// still gets a key no other item has.
pub fn place(list: &[(Uuid, &str)], after: Option<Uuid>, before: Option<Uuid>, top: bool) -> Result<String, Invalid> {
    let find = |id: Uuid| {
        list.iter().position(|(x, _)| *x == id).ok_or_else(|| Invalid::new("That neighbour is no longer in the list."))
    };
    let (lower, upper) = if let Some(a) = after {
        let i = find(a)?;
        (Some(list[i].1), list.get(i + 1).map(|x| x.1))
    } else if let Some(b) = before {
        let j = find(b)?;
        (j.checked_sub(1).map(|k| list[k].1), Some(list[j].1))
    } else if top {
        (None, list.first().map(|x| x.1))
    } else {
        (list.last().map(|x| x.1), None)
    };
    key_between(lower, upper)
}

/// `n` keys in order, evenly spread and short, for a list written at once (import, a new project).
pub fn spread(n: usize) -> Vec<String> {
    let mut width = 1;
    while 62usize.pow(width) <= n {
        width += 1;
    }
    let step = 62usize.pow(width) / (n + 1);
    (1..=n)
        .map(|i| {
            let mut value = i * step;
            let mut key = vec![b'0'; width as usize];
            for slot in key.iter_mut().rev() {
                *slot = DIGITS[value % 62];
                value /= 62;
            }
            while key.last() == Some(&b'0') {
                key.pop();
            }
            String::from_utf8(key).expect("digits are ASCII")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator, so the property runs are the same every time.
    struct XorShift(u64);
    impl XorShift {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    fn assert_sorted_unique(keys: &[String]) {
        for w in keys.windows(2) {
            assert!(w[0].as_bytes() < w[1].as_bytes(), "{:?} !< {:?}", w[0], w[1]);
        }
        assert!(keys.iter().all(|k| is_valid(k)), "{keys:?}");
    }

    #[test]
    fn positions_stay_ordered_under_random_inserts() {
        for seed in 1..=20u64 {
            let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut keys: Vec<String> = Vec::new();
            for _ in 0..500 {
                let at = rng.below(keys.len() + 1);
                let lower = at.checked_sub(1).map(|i| keys[i].as_str());
                let upper = keys.get(at).map(String::as_str);
                let key = key_between(lower, upper).unwrap();
                keys.insert(at, key);
            }
            assert_sorted_unique(&keys);
        }
    }

    #[test]
    fn positions_at_the_ends_grow_slowly() {
        let mut keys = vec![key_between(None, None).unwrap()];
        for _ in 0..1000 {
            let key = key_between(None, Some(&keys[0])).unwrap();
            keys.insert(0, key);
        }
        for _ in 0..1000 {
            let key = key_between(Some(keys.last().unwrap()), None).unwrap();
            keys.push(key);
        }
        assert_sorted_unique(&keys);
        assert!(keys.iter().all(|k| k.len() <= 256), "longest {}", keys.iter().map(String::len).max().unwrap());
    }

    #[test]
    fn positions_reject_bad_neighbours() {
        assert!(key_between(Some("b"), Some("a")).is_err());
        assert!(key_between(Some("a"), Some("a")).is_err());
        assert!(key_between(Some("a0"), None).is_err());
        assert!(key_between(Some("a-"), None).is_err());
        assert!(key_between(Some("a"), Some("b")).unwrap().as_bytes() > b"a".as_slice());
    }

    #[test]
    fn place_follows_anchors_against_the_current_list() {
        let ids: Vec<Uuid> = (1..=3).map(Uuid::from_u128).collect();
        let keys = spread(3);
        let list: Vec<(Uuid, &str)> = ids.iter().copied().zip(keys.iter().map(String::as_str)).collect();
        let between = |k: &str, lo: Option<&str>, hi: Option<&str>| {
            lo.is_none_or(|lo| lo < k) && hi.is_none_or(|hi| k < hi)
        };
        let k = place(&list, Some(ids[0]), None, true).unwrap();
        assert!(between(&k, Some(&keys[0]), Some(&keys[1])));
        // A stale "after 1, before 3" still lands right after 1.
        let k = place(&list, Some(ids[0]), Some(ids[2]), true).unwrap();
        assert!(between(&k, Some(&keys[0]), Some(&keys[1])));
        let k = place(&list, None, Some(ids[0]), true).unwrap();
        assert!(between(&k, None, Some(&keys[0])));
        assert!(between(&place(&list, None, None, true).unwrap(), None, Some(&keys[0])));
        assert!(between(&place(&list, None, None, false).unwrap(), Some(&keys[2]), None));
        assert!(place(&list, Some(Uuid::from_u128(9)), None, true).is_err());
        assert!(place(&[], None, None, true).is_ok());
    }

    #[test]
    fn spread_keys_are_short_and_ordered() {
        for n in [0, 1, 2, 61, 62, 63, 500, 5000] {
            let keys = spread(n);
            assert_eq!(keys.len(), n);
            assert_sorted_unique(&keys);
            assert!(keys.iter().all(|k| k.len() <= 3));
        }
        // And there is room around them.
        let keys = spread(3);
        assert!(key_between(None, Some(&keys[0])).is_ok());
        assert!(key_between(Some(&keys[2]), None).is_ok());
    }
}
