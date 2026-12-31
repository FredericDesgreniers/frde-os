//! Lets a real model design screens from the primitives alone, and takes pictures
//! of what it made: on a computer, in the light theme, and on a phone. The harness
//! and the screen are the real ones, and nothing in here says how anything looks.
//! `--system` takes pictures of the system's own screens instead, for free.
use crate::{model::{Model, DEFAULT}, vm::root};
use fos_harness::*;
use fos_sim::{looks::{looks, machine_with_only_a_theme}, photo::photo_of_the_whole_page};
use fos_ui::{Fonts, Node};
use fos_json::{json, Value};
use std::{collections::BTreeSet, fs, path::PathBuf, sync::Mutex, thread, time::Duration};

/// What the model is asked, as a person would.
const ASKED: &[(&str, &str)] = &[
    ("week", "Show me a week calendar with the hours of the day down the side, filled with an example week of a product designer, some of it overlapping. Let me press an event to see its details"),
    ("month", "Make a month calendar for December 2026 with example events in different colours, where I can press a day to see what's on"),
    ("roaster", "Design the website of a small coffee roaster in Porto called Norte: navigation, a big opening, their coffees, how they roast, opening hours and a footer"),
    ("landing", "Make a landing page for an app that identifies birds by their song, with an illustration, features, prices and questions people ask"),
    ("board", "Make a kanban board for a small team that launches a podcast, with example cards that I can move to the next column"),
    ("player", "Make a music player with an album cover you draw yourself, the song, a progress bar, controls that work, and the queue. Use made-up songs"),
    ("metrics", "Make a dashboard for an online shop with made-up numbers: key figures with their change, sales over the last 30 days as a line, sales by country, and the latest orders"),
    ("mail", "Design a mail app with folders, a list of example mails and the open mail beside it. Pressing a mail opens it"),
    ("chat", "Design a group chat with example messages about a hiking weekend, with bubbles, names, times, a shared plan and a box to write in that works"),
    ("recipe", "Show a recipe for shakshuka as a beautiful page, where I can change the number of people and tick off steps"),
    ("weather", "Design a weather screen for Lisbon with made-up data: now, the next hours as a curve, the week with a range for each day, wind, sun and rain"),
    ("trip", "Make an itinerary for a weekend in Kyoto with a boarding pass, a timeline for each day and a budget as a ring. Make up the details"),
    ("year", "Make a habit tracker that shows a whole year of running as small squares, one for each day, with example data, streaks and a button for today"),
    ("gantt", "Show an example project plan for building a garden house as a Gantt chart over 10 weeks, with phases, people, progress and a line for today"),
    ("front", "Make the front page of a made-up newspaper for a small harbour town, set like a real newspaper with columns"),
    ("shop", "Design a shop for house plants with a drawing for each plant, filters that work, prices and a basket"),
    ("settings", "Design the settings of a camera app with sections, switches, a choice between options, a slider and an account at the top. All of it should work with example values"),
    ("metro", "Draw the metro map of a made-up city with four lines and stations, next to a list of the next departures"),
    ("memory", "Make a memory game with 16 cards that uses icons"),
    ("profile", "Design a profile page for a made-up ceramics artist, with a cover, their work in a grid of different sizes that you draw, and a way to write to them"),
];

/// Everything after this in the instructions about views is made of the primitives.
const SHORT: (&str, &str) = ("And these are short for common boxes.", "- An `action` is any one command.");

/// A component in this answer that isn't one of the primitives.
fn ready_made(answer: &str) -> Option<&'static str> {
    let tight: String = answer.chars().filter(|c| !c.is_whitespace() && !matches!(c, '\\' | '"' | '\'')).collect();
    ["card", "heading", "stat", "badge", "progress", "chart", "list", "divider", "button"].into_iter().find(|t| {
        // As a tag, or as the data that it stands for.
        tight.match_indices(&format!("type:{t}")).any(|(i, m)| tight[i + m.len()..].starts_with([',', '}']))
            || answer.match_indices(&format!("<{t}")).any(|(i, m)| answer[i + m.len()..].starts_with([' ', '>', '/', '\\']))
    })
}

struct Made {
    id: &'static str,
    asked: &'static str,
    view: Value,
    said: String,
    steps: usize,
    secs: f64,
    cost: f64,
    tokens: u64,
    refused: Vec<String>,
}

fn names(node: &Node, out: &mut BTreeSet<String>) {
    node.walk(&mut |n| {
        out.insert(fos_json::to_value(n)["type"].as_str().unwrap().into());
    });
}

fn make(model: &Model, id: &'static str, asked: &'static str) -> Result<Made, String> {
    let (mut rt, mut now) = machine_with_only_a_theme("dark");
    rt.submit(now, Actor::User, Command::Prompt { text: asked.into() }).unwrap();
    let mut made = Made { id, asked, view: Value::Null, said: String::new(), steps: 0, secs: 0.0, cost: 0.0, tokens: 0, refused: vec![] };
    let mut tries = 0;
    while !rt.state().turns.is_empty() && made.steps < 8 {
        now += 1000;
        for s in rt.pump(now).unwrap() {
            let result = match &s.kind {
                EffectKind::Model { .. } => {
                    let results = s.request["results"].as_array().into_iter().flatten().filter_map(|r| r["result"].as_str());
                    let refused: Vec<String> = results.filter(|r| r.contains("rejected")).map(|r| r.chars().take(400).collect()).collect();
                    made.refused.extend(refused.into_iter().filter(|r| !made.refused.contains(r)).collect::<Vec<_>>());
                    made.steps += 1;
                    let mut request = s.request.clone();
                    let mut answer = model.ask(&request);
                    // Here it has to do without the ready-made ones.
                    while let Some(t) = answer.as_ref().ok().and_then(|a| ready_made(&a.text)).filter(|_| tries < 4) {
                        tries += 1;
                        let why = format!("view.save: rejected, there is no component \"{t}\" here. Make it from box, text, icon, input and canvas. Nothing was saved, so send all of it again");
                        request["results"].as_array_mut().unwrap().push(json!(why));
                        made.refused.push(format!("used {t}"));
                        if let Ok(a) = &answer {
                            (made.secs, made.cost, made.tokens, made.steps) = (made.secs + a.secs, made.cost + a.cost.unwrap_or(0.0), made.tokens + a.tokens_out, made.steps + 1);
                        }
                        answer = model.ask(&request);
                    }
                    match answer {
                        Ok(a) => {
                            made.secs += a.secs;
                            made.cost += a.cost.unwrap_or(0.0);
                            made.tokens += a.tokens_out;
                            EffectResult::Ok(a.text)
                        }
                        Err(why) => {
                            made.refused.push(why.clone());
                            thread::sleep(Duration::from_secs(2));
                            EffectResult::Failed(why)
                        }
                    }
                }
                _ => EffectResult::Failed("not in this gallery".into()),
            };
            rt.effect_done(now, s.id, result).unwrap();
        }
    }
    let state = rt.state();
    made.said = state.chat.iter().filter(|c| c.from == Chat::Agent).map(|c| c.text.clone()).collect::<Vec<_>>().join(" ");
    let name = state.open_on(0).ok_or_else(|| format!("no view is open. {} {:?}", made.said, made.refused))?;
    let v = &state.views[name];
    made.view = if v.is_app() { json!({"name": name, "code": &*v.code}) } else { json!({"name": name, "tree": v.tree}) };
    Ok(made)
}

/// Take the pictures, and say which components it's made of.
fn develop(folder: &std::path::Path, id: &str, view: &Value) -> Result<BTreeSet<String>, String> {
    let mut fonts = Fonts::new();
    let mut used = BTreeSet::new();
    for (theme, width, ending) in [("dark", 1160, ""), ("light", 1160, "-light"), ("dark", 390, "-phone")] {
        let (mut rt, now) = machine_with_only_a_theme(theme);
        let mut save = view.clone();
        save["do"] = json!("view.save");
        for c in [save, json!({"do": "view.open", "name": view["name"]})] {
            let c: Command = fos_json::from_value(c).map_err(|e| e.to_string())?;
            if let Outcome::Rejected(why) = rt.submit(now, Actor::User, c).unwrap() {
                return Err(format!("{why:?}"));
            }
        }
        let state = rt.state();
        let (live, v) = (Live(state, now), &state.views[view["name"].as_str().unwrap()]);
        let tree = if v.is_app() { fos_app::Program::new(&v.code, v.born, &live)?.view(&v.vars, &live)? } else { v.tree.clone() };
        names(&tree, &mut used);
        fs::write(folder.join(format!("{id}{ending}.png")), photo_of_the_whole_page(state, width, &mut fonts)?.png()).map_err(|e| e.to_string())?;
    }
    Ok(used)
}

/// The system's own screens, in the states that people see them in.
fn system() {
    let folder = root().join("run/gallery/system");
    fs::create_dir_all(&folder).unwrap();
    for (name, photo) in looks() {
        fs::write(folder.join(format!("{name}.png")), photo.png()).unwrap();
    }
    println!("{}", folder.display());
}

/// `--again` takes new pictures of what was made before, without a model.
pub fn run(args: &[String]) {
    if args.iter().any(|a| a == "--system") {
        return system();
    }
    let only: Option<Vec<&str>> = args.iter().find_map(|a| a.strip_prefix("--only=")).map(|o| o.split(',').collect());
    let name = args.iter().find(|a| !a.starts_with("--")).map_or(DEFAULT, |a| a);
    let folder: PathBuf = root().join("run/gallery").join(name.replace(['/', '@'], "-"));
    fs::create_dir_all(&folder).unwrap();
    let wanted: Vec<_> = ASKED.iter().filter(|(id, _)| only.as_ref().is_none_or(|o| o.contains(id))).collect();
    let again = args.iter().any(|a| a == "--again");
    let model = (!again).then(|| {
        let mut m = Model::open(name).unwrap_or_else(|why| panic!("{why}"));
        let (from, to) = (m.instructions.find(SHORT.0).unwrap(), m.instructions.find(SHORT.1).unwrap());
        m.instructions.replace_range(from..to, "");
        // Nor do the examples further on show them.
        for (old, new) in [("<heading>", "<text size={20}>"), ("</heading>", "</text>"), ("<button", "<text pad={[8, 14]} radius={11} fill=\"control\""), ("</button>", "</text>"), ("put a button for each in one card", "put a box to press for each in one box")] {
            m.instructions = m.instructions.replace(old, new);
        }
        m
    });
    let queue = Mutex::new(wanted);
    thread::scope(|s| {
        for _ in 0..if again { 8 } else { 20 } {
            s.spawn(|| loop {
                let Some((id, asked)) = queue.lock().unwrap().pop() else { break };
                let file = folder.join(format!("{id}.json"));
                if let Some(model) = &model {
                    match make(model, id, asked) {
                        Ok(m) => {
                            let all = json!({"id": m.id, "asked": m.asked, "model": model.name, "said": m.said, "steps": m.steps, "secs": m.secs, "cost": m.cost, "tokens": m.tokens, "refused": m.refused, "view": m.view});
                            fs::write(&file, fos_json::to_string_pretty(&all)).unwrap();
                        }
                        Err(why) => {
                            println!("{id}: {why}");
                            continue;
                        }
                    }
                }
                let Ok(text) = fs::read_to_string(&file) else { continue };
                let all: Value = fos_json::from_str(&text).unwrap();
                match develop(&folder, id, &all["view"]) {
                    Ok(used) => println!("{id}: {} steps, {:.0} s, {} tokens, ${:.4}, made of {}", all["steps"], all["secs"].as_f64().unwrap(), all["tokens"], all["cost"].as_f64().unwrap(), used.into_iter().collect::<Vec<_>>().join(" ")),
                    Err(why) => println!("{id}: {why}"),
                }
                for r in all["refused"].as_array().into_iter().flatten() {
                    println!("    {}", r.as_str().unwrap_or("").replace('\n', " "));
                }
            });
        }
    });
    println!("{}", folder.display());
}
