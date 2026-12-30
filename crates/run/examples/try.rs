use fos_run::App; use fos_app::*; use fos_json::Value;
struct Nothing;
impl Host for Nothing { fn now(&self)->u64{1_798_365_600_000} fn read(&self,p:&str)->Option<String>{(p=="a.txt").then(||"one\ntwo".into())} fn spent(&self,_:u64){} fn files(&self)->Vec<String>{vec!["a.txt".into()]} }
fn main(){ let c=std::env::args().nth(1).unwrap(); let c=if c.contains("out"){c}else{format!("out = ({c})")};
 let code=format!("function view() {{ return [] }}\nlet out;\n\n{c}\nos(out);");
 match App::start(&code,&Value::Null,&Nothing){Ok((_,d))=>println!("{} {}",d.commands.last().unwrap(),d.printed),Err(e)=>println!("ERR {e}")} }
