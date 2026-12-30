use fos_app::Host; use std::cell::Cell;
struct H(Cell<u32>,Cell<u64>); impl Host for H { fn now(&self)->u64{ self.0.set(self.0.get()+1); if self.1.get() > 1_000_000 {10} else {0} } fn read(&self,_:&str)->Option<String>{None} fn spent(&self,n:u64){self.1.set(self.1.get()+n)} fn files(&self)->Vec<String>{vec![]} }
fn main() {
  let code = format!("const o = {{a: 1}}, l = Array(20000), e = []; {{ let z = 1; function f() {{ {} }} while (now() < 10) try {{ f() }} catch (e) {{}} }}", "function g() {}".repeat(14600));
  let h = H(Cell::new(0),Cell::new(0)); println!("{:?} {} {}", fos_run::script(&code, &h).error, h.0.get(), h.1.get());
}
