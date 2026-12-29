//! Shows the app on the page. It runs in the harness, and this only draws it.
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_app::{Press, Program};
use fos_harness::{Command, Live, State, View};
use fos_ui::{At, Node, Tone};
use fos_json::{json, Value};

pub struct Shown {
    pub name: String,
    code: String,
    born: u64,
    /// Which files there were. What it did as it started may be from any of them.
    files: Vec<(String, u64)>,
    program: Result<Program, String>,
    stopped: bool,
}

/// Each file, and the event that made it what it is.
fn files(state: &State) -> impl Iterator<Item = (&String, u64)> {
    state.files.iter().map(|(path, f)| (path, f.event))
}

impl Shown {
    pub fn new(name: &str, view: &View, state: &State) -> Shown {
        Shown {
            name: name.into(),
            code: view.code.clone(),
            born: view.born,
            files: files(state).map(|(path, event)| (path.clone(), event)).collect(),
            program: Program::new(&view.code, view.born, &Live(state, state.now)),
            stopped: false,
        }
    }

    pub fn is(&self, name: &str, view: &View) -> bool {
        self.name == name && self.born == view.born && self.code == view.code
    }

    pub fn wants_keys(&self) -> bool {
        !self.stopped && self.program.as_ref().is_ok_and(|p| p.keys)
    }

    pub fn sync(&mut self, view: &View, state: &State) {
        if !files(state).eq(self.files.iter().map(|(path, event)| (path, *event))) {
            *self = Shown::new(&self.name, view, state);
        }
        self.stopped = view.error.is_some();
    }

    pub fn tree(&self, view: &View, live: &Live) -> Node {
        let tree = match (&view.error, &self.program) {
            (Some(e), _) | (None, Err(e)) => Err(e.clone()),
            (None, Ok(p)) => p.view(&view.vars, live),
        };
        tree.unwrap_or_else(|why| self.problem(&why))
    }

    fn problem(&self, why: &str) -> Node {
        let ask = format!("The app \"{}\" stopped with this error: {why}\nFix its code.", self.name);
        let button = |label: &str, primary, action| Node::Button { label: label.into(), primary, action };
        let restart = |fresh: bool| json!({"do": "app.restart", "name": self.name, "fresh": fresh});
        let buttons = vec![
            button("Fix it", true, json!({"do": "prompt", "text": ask})),
            button("Try again", false, restart(false)),
            button("Erase its data and restart", false, restart(true)),
        ];
        let words = vec![Node::text("Your data is safe.", Tone::Normal), crate::pages::small(why, Tone::Muted), Node::Row { children: buttons }];
        let card = Node::Card { title: format!("{} stopped working", self.name), children: words };
        Node::Column { children: vec![Node::Heading { text: self.name.clone() }, card] }
    }

    /// The command for pressing something that calls a function of the app.
    /// `None` if the action is a command of its own.
    pub fn press(&self, tree: &Node, action: &Value, fields: &BTreeMap<String, String>, at: Option<At>) -> Option<Command> {
        if action["do"] != fos_app::CALL {
            return None;
        }
        // The label too, in case the app has changed since it was drawn.
        let button = fos_app::buttons(tree).into_iter().find(|(_, a)| a == action).map(|(label, _)| label);
        let mut inputs: Vec<&String> = vec![];
        tree.walk(&mut |n| {
            if let Node::Input { name, .. } = n {
                inputs.push(name);
            }
        });
        let typed = fields.iter().filter(|(k, _)| inputs.contains(k));
        let form = typed.map(|(k, v)| (k.to_string(), Value::from(v.as_str()))).collect();
        let mut press = Press { button: button.filter(|_| at.is_none()), n: action["n"].as_u64().map(|n| n as usize), form, ..Default::default() };
        match at {
            None => press.key = action["key"].as_str().filter(|k| !k.is_empty()).map(String::from),
            Some(At::Canvas(x, y)) => press.at = Some((x, y)),
            Some(At::Map(lat, lon)) => press.place = Some((lat, lon)),
        }
        Some(Command::AppPress { name: self.name.clone(), press })
    }
}
