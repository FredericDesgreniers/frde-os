//! The internet of `far` for tests that frde-lang compiled. It hears questions and says answers.
use fos_sim::{far::{authority, Far}, pipe::*};
use std::{collections::BTreeMap, io::{stdin, stdout, Write}};

fn main() {
    let (mut questions, mut answers) = (stdin().lock(), stdout().lock());
    let mut all = BTreeMap::new();
    // Until the test that asks has gone.
    while let Ok(q) = receive(&mut questions) {
        let id = number(&q[1]);
        let answer = match q[0][0] {
            NEW => {
                all.insert(id, Far::new(number(&q[2])));
                vec![]
            }
            STEP => {
                let leases = u32::try_from(number(&q[3])).ok();
                let (frames, posted) = all.get_mut(&id).unwrap().step(number(&q[2]), leases, q[4..].to_vec());
                let count = (frames.len() as u64).to_le_bytes().to_vec();
                [vec![count], frames, posted.into_iter().map(String::into_bytes).collect()].concat()
            }
            DROP => {
                all.remove(&id);
                vec![]
            }
            AUTHORITY => vec![authority()],
            _ => panic!("nobody asks that"),
        };
        send(&mut answers, &answer.iter().map(|a| &a[..]).collect::<Vec<_>>()).unwrap();
        answers.flush().unwrap();
    }
}
