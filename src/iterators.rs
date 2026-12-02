use std::iter::Peekable;
use crate::traits::TimestampedWithF64;

struct Deduplicator<'a, T> {
    is_equal: fn(&T, &T) -> bool,
    most_recent: Option<T>,
    src_iter: Box<dyn Iterator<Item=T> + 'a>,
}
impl<'a, T: Copy> Iterator for Deduplicator<'a, T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            match self.src_iter.next() {
                Some(v) => {
                    if let Some(mr) = self.most_recent && (self.is_equal)(&v, &mr) {
                        continue;
                    }
                    self.most_recent = Some(v);
                    return Some(v);
                }
                None => return None,
            }
        }
    }
}

pub fn deduplicator<'a, T: Copy +'a>(
    is_equal: fn(&T, &T) -> bool,
    src_iter: impl Iterator<Item=T> + 'a,
)
    -> Box<dyn Iterator<Item=T> + 'a>
{
    Box::new(
        Deduplicator {
            is_equal,
            most_recent: None,
            src_iter: Box::new(src_iter),
        }
    )
}


struct TimeJoiningIterator<
    'a,
    V1: Copy + TimestampedWithF64,
    V2: Copy + TimestampedWithF64,
    J: Copy + TimestampedWithF64,
> {
    joiner: fn(&V1, &V2) -> J,
    src_a: Peekable<Box<dyn Iterator<Item=V1> + 'a>>,
    src_b: Peekable<Box<dyn Iterator<Item=V2> + 'a>>,
    mr_a: Option<V1>,
    mr_b: Option<V2>,
}

impl<
    'a,
    V1: Copy + TimestampedWithF64,
    V2: Copy + TimestampedWithF64,
    J: Copy + TimestampedWithF64,
> Iterator
for TimeJoiningIterator<'a, V1, V2, J> {
    type Item = J;

    fn next(&mut self) -> Option<Self::Item> {
        // if I have both mr_*, the oldest available must be advanced
        // if I do not have them - I take both and advance the oldest until the next item is larger than another one
        loop {
            // Advance the earliest one of the available ones
            let next_a = self.src_a.peek();
            let next_b = self.src_b.peek();
            match (next_a, next_b) {
                (None, None) => return None,
                (Some(_), None) => { self.mr_a = self.src_a.next() },
                (None, Some(_)) => { self.mr_b = self.src_b.next() },
                (Some(next_a), Some(next_b)) => {
                    let ts_next_a = next_a.get_time();
                    let ts_next_b = next_b.get_time();
                    if ts_next_a < ts_next_b {
                        self.mr_a = self.src_a.next();
                    } else if ts_next_a > ts_next_b {
                        self.mr_b = self.src_b.next();
                    } else {
                        self.mr_a = self.src_a.next();
                        self.mr_b = self.src_b.next();
                    }
                }
            }
            // Is there a match?
            if let Some(a) = self.mr_a && let Some(b) = self.mr_b {
                return Some((self.joiner)(&a, &b));
            }
        }
    }
}

pub fn join_by_timestamps<'a, V1, V2, J>(
    joiner: fn(&V1, &V2) -> J,
    src_a: impl Iterator<Item=V1> + 'a,
    src_b: impl Iterator<Item=V2> + 'a,
) -> impl Iterator<Item=J> + 'a
where
    V1: Copy + TimestampedWithF64 + 'a,
    V2: Copy + TimestampedWithF64 + 'a,
    J:  Copy + TimestampedWithF64 + 'a,
{
    let src_a: Box<dyn Iterator<Item=V1>> = Box::new(src_a);
    let src_b: Box<dyn Iterator<Item=V2>> = Box::new(src_b);
    TimeJoiningIterator {
        joiner,
        src_a: src_a.peekable(),
        src_b: src_b.peekable(),
        mr_a: None,
        mr_b: None,
    }
}