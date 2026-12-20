//! Docker detach sequences, including sequences split between transport frames.
mod detach_sequence;
mod feed;

use detach_sequence::detach_sequence;
use feed::feed;

pub(super) struct Keys {
    sequence: Vec<u8>,
    pending: Vec<u8>,
}

impl Keys {
    pub(super) fn parse(value: Option<&str>) -> Result<Self, &'static str> {
        let value = value.filter(|v| !v.is_empty()).unwrap_or("ctrl-p,ctrl-q");
        let sequence = detach_sequence(value.as_bytes()).ok_or("invalid detach keys")?;
        Ok(Self { sequence, pending: Vec::new() })
    }

    pub(super) fn finish(&mut self) -> Vec<u8> { std::mem::take(&mut self.pending) }

    pub(super) fn feed(&mut self, input: &[u8]) -> (Vec<u8>, bool) { feed(&self.sequence, &mut self.pending, input) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_and_overlapping_sequences_preserve_input() {
        let mut keys = Keys::parse(Some("a,a,b")).unwrap();
        assert_eq!(keys.feed(b"za"), (b"z".to_vec(), false));
        assert_eq!(keys.feed(b"aac"), (b"aaac".to_vec(), false));
        assert_eq!(keys.feed(b"aa"), (vec![], false));
        assert_eq!(keys.feed(b"bignored"), (vec![], true));
        let mut keys = Keys::parse(None).unwrap();
        assert_eq!(keys.feed(&[16]), (vec![], false));
        assert_eq!(keys.feed(&[17]), (vec![], true));
    }

    #[test]
    fn invalid_and_default_sequences() {
        assert!(Keys::parse(Some("ctrl-foo")).is_err());
        assert!(Keys::parse(Some("ctrl-p,")).is_err());
        assert_eq!(Keys::parse(Some("")).unwrap().feed(&[16, 17]), (vec![], true));
        let mut keys = Keys::parse(None).unwrap();
        keys.feed(&[16]);
        assert_eq!(keys.finish(), vec![16]);
    }
}
