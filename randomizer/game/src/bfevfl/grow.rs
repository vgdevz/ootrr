use super::flow::{Event, Flow, Kind, NONE};
use crate::error::{Error, Res};

pub fn idx(n: usize) -> Res<u16> {
    u16::try_from(n).ok().filter(|i| *i != NONE).ok_or(Error::Format("bfevfl: too many entries in the flow"))
}

pub fn idx16(n: usize) -> Res<u16> {
    u16::try_from(n).map_err(|_| Error::Format("bfevfl: index does not fit in 16 bits"))
}

impl Flow {
    pub fn push(&mut self, name: String, kind: Kind) -> Res<u16> {
        let i: u16 = idx(self.events.len())?;
        self.events.push(Event { name, kind });
        Ok(i)
    }

    pub fn push_as(&mut self, prefix: &str, kind: Kind) -> Res<u16> {
        let i: u16 = idx(self.events.len())?;
        self.events.push(Event { name: format!("{prefix}{i}"), kind });
        Ok(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow(n: usize) -> Flow {
        let e: Event = Event { name: String::new(), kind: Kind::Label { hash: 0 } };
        Flow { name: "F".to_string(), actors: Vec::new(), events: vec![e; n], entries: Vec::new() }
    }

    #[test]
    fn idx_stops_below_the_none_value() {
        assert_eq!(idx(0).unwrap(), 0);
        assert_eq!(idx(0xFFFE).unwrap(), 0xFFFE);
        assert!(idx(0xFFFF).is_err());
        assert!(idx(0x1_0000).is_err());
        assert!(idx(usize::MAX).is_err());
    }

    #[test]
    fn idx16_takes_every_16_bit_value() {
        assert_eq!(idx16(0).unwrap(), 0);
        assert_eq!(idx16(0xFFFE).unwrap(), 0xFFFE);
        assert_eq!(idx16(0xFFFF).unwrap(), NONE);
        assert!(idx16(0x1_0000).is_err());
        assert!(idx16(usize::MAX).is_err());
    }

    #[test]
    fn push_appends_under_the_given_name_and_returns_the_index() {
        let mut f: Flow = flow(2);
        let i: u16 = f.push("Mine".to_string(), Kind::Join { next: NONE }).unwrap();
        assert_eq!(i, 2);
        assert_eq!(f.events.len(), 3);
        assert_eq!(f.events[2], Event { name: "Mine".to_string(), kind: Kind::Join { next: NONE } });
    }

    #[test]
    fn push_as_names_the_event_by_prefix_and_index() {
        let mut f: Flow = flow(0);
        assert_eq!(f.push_as("P", Kind::Label { hash: 1 }).unwrap(), 0);
        assert_eq!(f.push_as("P", Kind::Label { hash: 2 }).unwrap(), 1);
        assert_eq!(f.push_as("", Kind::Label { hash: 3 }).unwrap(), 2);
        let names: Vec<&str> = f.events.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["P0", "P1", "2"]);
    }

    #[test]
    fn a_flow_never_grows_an_event_at_the_none_index() {
        let mut f: Flow = flow(0xFFFE);
        assert_eq!(f.push_as("P", Kind::Label { hash: 0 }).unwrap(), 0xFFFE);
        assert_eq!(f.events[0xFFFE].name, "P65534");
        assert!(f.push_as("P", Kind::Label { hash: 0 }).is_err());
        assert!(f.push("Q".to_string(), Kind::Label { hash: 0 }).is_err());
        assert_eq!(f.events.len(), 0xFFFF);
    }
}
