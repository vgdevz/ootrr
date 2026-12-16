use super::flow::{Flow, Kind, NONE};
use std::collections::BTreeSet as BS;

impl Kind {
    pub fn nexts(&self) -> Vec<u16> {
        match self {
            Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => vec![*next],
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().map(|c| c.ev).collect(),
            Kind::Fork { join, forks } => forks.iter().copied().chain([*join]).collect(),
            Kind::Label { .. } => Vec::new(),
        }
    }
}

impl Flow {
    pub fn reach(&self, from: impl IntoIterator<Item = u16>) -> BS<u16> {
        let mut seen: BS<u16> = BS::new();
        let mut todo: Vec<u16> = from.into_iter().collect();
        while let Some(i) = todo.pop() {
            if i == NONE || usize::from(i) >= self.events.len() || !seen.insert(i) {
                continue;
            }
            todo.extend(self.events[usize::from(i)].kind.nexts());
        }
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::super::flow::{Case, Event};
    use super::*;

    fn flow(kinds: Vec<Kind>) -> Flow {
        let events: Vec<Event> = kinds.into_iter().enumerate().map(|(i, kind)| Event { name: format!("E{i}"), kind }).collect();
        Flow { name: "F".to_string(), actors: Vec::new(), events, entries: Vec::new() }
    }

    fn act(next: u16) -> Kind {
        Kind::Action { next, actor: 0, act: 0, params: None }
    }

    fn cases(v: &[u16]) -> Vec<Case> {
        v.iter().enumerate().map(|(i, ev)| Case { val: i as u32, ev: *ev }).collect()
    }

    #[test]
    fn nexts_lists_every_way_out_of_each_kind() {
        assert_eq!(act(3).nexts(), vec![3]);
        assert_eq!(act(NONE).nexts(), vec![NONE]);
        assert_eq!(Kind::Join { next: 4 }.nexts(), vec![4]);
        assert_eq!(Kind::Sub { next: 5, params: None, flow: String::new(), entry: "E".to_string() }.nexts(), vec![5]);
        assert_eq!(Kind::Switch { actor: 0, query: 0, cases: cases(&[1, NONE, 1]), params: None }.nexts(), vec![1, NONE, 1]);
        assert_eq!(Kind::SubSwitch { cases: cases(&[7, 8]), params: None, flow: String::new(), entry: "E".to_string() }.nexts(), vec![7, 8]);
        assert_eq!(Kind::Fork { join: 9, forks: vec![2, 3] }.nexts(), vec![2, 3, 9]);
        assert!(Kind::Label { hash: 1 }.nexts().is_empty());
    }

    #[test]
    fn reach_follows_every_kind_and_stops_at_ends_and_loops() {
        let f: Flow = flow(vec![
            Kind::Switch { actor: 0, query: 0, cases: cases(&[1, 2]), params: None },
            act(0),
            Kind::Fork { join: 4, forks: vec![3] },
            Kind::Sub { next: NONE, params: None, flow: String::new(), entry: "E".to_string() },
            Kind::Join { next: 5 },
            Kind::SubSwitch { cases: cases(&[6]), params: None, flow: String::new(), entry: "E".to_string() },
            Kind::Label { hash: 0 },
            act(8),
            act(NONE),
        ]);
        assert_eq!(f.reach([0]).into_iter().collect::<Vec<u16>>(), vec![0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(f.reach([7]).into_iter().collect::<Vec<u16>>(), vec![7, 8]);
        assert_eq!(f.reach([8, 6]).into_iter().collect::<Vec<u16>>(), vec![6, 8]);
    }

    #[test]
    fn reach_leaves_out_none_and_indexes_past_the_end() {
        let f: Flow = flow(vec![act(1), act(40)]);
        assert_eq!(f.reach([0]).into_iter().collect::<Vec<u16>>(), vec![0, 1]);
        assert!(f.reach([NONE]).is_empty());
        assert!(f.reach([2]).is_empty());
        assert!(f.reach(Vec::new()).is_empty());
    }
}
