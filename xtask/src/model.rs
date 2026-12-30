//! Real models, through OpenRouter. The key stays on this computer: the machine
//! only ever sees the answers.
use fos_json::{json, Value};
use std::{path::PathBuf, time::{Duration, Instant}};

/// Of 12 cheap ones in December 2026, none was as good and faster. With less thought it's as good at
/// everyday requests, but the screens that it designs look plainer.
pub const DEFAULT: &str = "meta/muse-ember-1.1@low";
/// Shorter than the machine waits in silence, so it hears why a call failed.
const TIMEOUT: Duration = Duration::from_secs(55);

pub struct Model {
    /// As on OpenRouter, with how hard to think after an `@`, as in `x/y@low`.
    pub name: String,
    /// What it's told before every request.
    pub instructions: String,
    key: String,
    agent: ureq::Agent,
}

#[derive(Debug, Default)]
pub struct Answer {
    pub text: String,
    pub secs: f64,
    pub tokens_in: u64,
    /// Of those, how many the service still had from an earlier call. They cost a tenth or less.
    pub tokens_kept: u64,
    pub tokens_out: u64,
    /// In dollars, if we heard.
    pub cost: Option<f64>,
}

impl Answer {
    /// As the machine gets it: the answer, and a last line that says what it cost.
    pub fn told(&self) -> String {
        // Always, or a model could end its answer with a line like that itself.
        format!("{}\ncost {}", self.text, self.cost.map_or("unknown".into(), |c| c.to_string()))
    }
}

impl Model {
    /// The model the user asked for. None means the simulated one, which is
    /// also what runs when there is no key.
    pub fn choose(name: Option<&str>) -> Result<Option<Model>, String> {
        if name == Some("simulated") {
            return Ok(None);
        }
        match (Self::open(name.unwrap_or(DEFAULT)), name) {
            (Ok(m), _) => Ok(Some(m)),
            (Err(_), None) => Ok(None),
            (Err(why), Some(_)) => Err(why),
        }
    }

    pub fn open(name: &str) -> Result<Model, String> {
        let path = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/frde-os/openrouter-key");
        let key = std::fs::read_to_string(&path).map_err(|e| format!("No OpenRouter key in {}: {e}", path.display()))?;
        let config = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).build();
        Ok(Model { name: name.into(), instructions: fos_harness::INSTRUCTIONS.into(), key: key.trim().into(), agent: config.into() })
    }

    pub fn ask(&self, request: &Value) -> Result<Answer, String> {
        let (name, effort) = self.name.split_once('@').unwrap_or((&self.name, ""));
        let body = question(name, effort, &self.instructions, request);
        let start = Instant::now();
        let sent = self
            .agent
            .post("https://openrouter.ai/api/v1/chat/completions")
            .header("Authorization", &format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .send(body.to_string());
        let mut r = sent.map_err(|e| format!("OpenRouter can't be reached: {e}"))?;
        let status = r.status().as_u16();
        let text = r.body_mut().read_to_string().map_err(|e| format!("OpenRouter's answer was cut off: {e}"))?;
        let v: Value = fos_json::from_str(&text).unwrap_or_default();
        let choice = &v["choices"][0];
        // A failure can also arrive inside a successful answer.
        if let Some(why) = [&v["error"], &choice["error"]].iter().find_map(|e| e["message"].as_str()) {
            return Err(match status {
                401 => "OpenRouter refused the key".into(),
                402 => "the OpenRouter account is out of credit".into(),
                429 => "the model is busy".into(),
                _ => format!("OpenRouter: {why}"),
            });
        }
        let answer = choice["message"]["content"].as_str().unwrap_or("").trim();
        if answer.is_empty() {
            return Err(format!("the model sent an empty answer (status {status})"));
        }
        let usage = &v["usage"];
        Ok(Answer {
            text: answer.into(),
            secs: start.elapsed().as_secs_f64(),
            tokens_in: usage["prompt_tokens"].as_u64().unwrap_or(0),
            tokens_kept: usage["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0),
            tokens_out: usage["completion_tokens"].as_u64().unwrap_or(0),
            cost: usage["cost"].as_f64(),
        })
    }
}

/// What OpenRouter is asked.
fn question(name: &str, effort: &str, instructions: &str, request: &Value) -> Value {
    let mut body = json!({
        "model": name,
        "messages": [
            // The same every time, so the service may keep them ready for the next call. Some only do
            // when they're marked. What comes after them changes with every step, so it isn't.
            {"role": "system", "content": [{"type": "text", "text": instructions, "cache_control": {"type": "ephemeral"}}]},
            {"role": "user", "content": request.to_string()},
        ],
        // Every call goes to the service that has the instructions ready, as long as it answers.
        "session_id": "instructions",
        "response_format": {"type": "json_object"},
        // Only services that take the options above, and that promise to keep nothing:
        // what we send can hold someone's mail.
        "provider": {"require_parameters": true, "data_collection": "deny", "zdr": true},
        "max_tokens": 8000,
    });
    if !effort.is_empty() {
        body["reasoning"] = json!({"effort": effort});
    }
    body
}

#[cfg(test)]
#[test]
fn what_it_cost_is_always_the_last_line() {
    let told = |cost| Answer { text: "{}".into(), cost, ..Default::default() }.told();
    assert_eq!((told(Some(0.0012)), told(None)), ("{}\ncost 0.0012".into(), "{}\ncost unknown".into()));
}

#[cfg(test)]
#[test]
fn nobody_keeps_what_the_model_is_asked() {
    let asked = question("a/b", "", "", &json!({}));
    assert_eq!((&asked["provider"]["zdr"], &asked["provider"]["data_collection"]), (&json!(true), &json!("deny")));
}

#[cfg(test)]
#[test]
fn only_the_instructions_are_marked_to_be_kept_ready() {
    let asked = |step: u64| question("a/b", "low", "Be kind.", &json!({"step": step}));
    let (one, two) = (asked(1), asked(2));
    let instructions = json!({"role": "system", "content": [{"type": "text", "text": "Be kind.", "cache_control": {"type": "ephemeral"}}]});
    assert_eq!((&one["messages"][0], &two["messages"][0]), (&instructions, &instructions));
    assert_eq!(one["messages"][1], json!({"role": "user", "content": "{\"step\":1}"}));
    // Without this, each call may go to another service, which doesn't have them.
    assert!(one["session_id"].is_string() && one["session_id"] == two["session_id"]);
}
