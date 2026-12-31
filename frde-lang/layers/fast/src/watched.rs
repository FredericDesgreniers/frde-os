use crate::*;
use std::{ops::Deref, rc::Rc};

/// A function together with what was found out about it, which is forgotten as soon as anyone gets it to change it.
pub struct Watched {
    f: Func,
    changed: bool,
    over: Option<(Rc<Dominators>, WhereEachBlockLeads)>,
    whose: Option<Rc<Whose>>,
}
impl Watched {
    pub fn new(f: Func) -> Watched {
        Watched { f, changed: false, over: None, whose: None }
    }
    pub fn done(self) -> Func {
        self.f
    }
    pub fn to_change(&mut self) -> &mut Func {
        self.changed = true;
        self.whose = None;
        &mut self.f
    }
    pub fn over(&mut self) -> Rc<Dominators> {
        if let Some((over, leads)) = &self.over {
            if !self.changed || leads.is_still_so(&self.f) {
                self.changed = false;
                assert!(!cfg!(feature = "sound") || over.order == Dominators::new(&self.f).order, "an outdated overview");
                return over.clone();
            }
        }
        let over = Rc::new(Dominators::new(&self.f));
        self.over = Some((over.clone(), WhereEachBlockLeads::new(&self.f)));
        self.changed = false;
        over
    }
    pub fn whose(&mut self) -> Rc<Whose> {
        if let Some(whose) = &self.whose {
            return whose.clone();
        }
        let over = self.over();
        let whose = Rc::new(Whose::new(&self.f, &over.order));
        self.whose = Some(whose.clone());
        whose
    }
}
impl Deref for Watched {
    type Target = Func;
    fn deref(&self) -> &Func {
        &self.f
    }
}

struct WhereEachBlockLeads(Vec<B>);
impl WhereEachBlockLeads {
    fn new(f: &Func) -> WhereEachBlockLeads {
        let mut all = Vec::with_capacity(f.blocks.len() * 3);
        for b in &f.blocks {
            all.extend(b.end.targets().map(|t| t.b));
            all.push(NONE);
        }
        WhereEachBlockLeads(all)
    }
    fn is_still_so(&self, f: &Func) -> bool {
        let mut was = self.0.iter();
        f.blocks.iter().all(|b| b.end.targets().all(|t| was.next() == Some(&t.b)) && was.next() == Some(&NONE)) && was.next().is_none()
    }
}
