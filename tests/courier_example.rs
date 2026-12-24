//! Runs `examples/courier_practice_job.rs` as a program, against a small stand-in for practice
//! mode that refuses a step out of order.

#![cfg(feature = "async")]

#[path = "support/contract.rs"]
mod contract;
mod support;

use std::process::Output;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use support::{api_error, ok, stub, Reply, Seen, TEST_KEY};

/// A practice job with one pickup and `drops` drop-offs.
struct Practice {
    examples: Arc<dyn Fn(&str) -> Value + Send + Sync>,
    job_id: String,
    rider_id: String,
    stops: Vec<Value>,
    taken: bool,
    arrived: bool,
    next: usize,
}

fn lat(stop: usize) -> f64 {
    6.0 + stop as f64 / 10.0
}

impl Practice {
    fn new(drops: usize) -> Self {
        let yaml = contract::generate::read_contract(contract::sdk()).unwrap();
        let examples = Arc::new(move |name: &str| contract::example_data(&yaml, name));
        let job_id = examples("createPracticeJob")["jobId"]
            .as_str()
            .unwrap()
            .to_owned();
        let requests = examples("listJobRequests");
        let rider_id = requests["items"][0]["offers"][0]["riderId"]
            .as_str()
            .unwrap()
            .to_owned();
        let template = examples("getJob")["stops"][0].clone();
        let stops = (0..=drops)
            .map(|i| {
                let mut stop = template.clone();
                stop["id"] = json!(format!("stop-{i}"));
                stop["kind"] = json!(if i == 0 { "PICKUP" } else { "DROPOFF" });
                stop["position"] = json!(i + 1);
                stop["codeRequired"] = json!(true);
                stop
            })
            .collect();
        Self {
            examples,
            job_id,
            rider_id,
            stops,
            taken: false,
            arrived: false,
            next: 0,
        }
    }

    fn job(&self) -> Value {
        let mut job = (self.examples)("getJob");
        job["id"] = json!(self.job_id);
        job["riderId"] = json!(self.rider_id);
        let over = self.next >= self.stops.len();
        job["status"] = json!(if over { "DELIVERED" } else { "IN_TRANSIT" });
        job["nextStopId"] = self
            .stops
            .get(self.next)
            .map_or(Value::Null, |s| s["id"].clone());
        job["stops"] = json!(self.stops);
        let mut practice = (self.examples)("listJobRequests")["items"][0]["practice"].clone();
        practice["dropoffCode"] = json!("0482");
        practice["standHere"] = json!({ "lat": lat(self.next), "lon": 3.0 });
        job["practice"] = practice;
        job
    }

    fn finish(&mut self) -> Reply {
        self.next += 1;
        self.arrived = false;
        let mut done = (self.examples)("completeStop");
        done["nextStopId"] = self
            .stops
            .get(self.next)
            .map_or(Value::Null, |s| s["id"].clone());
        ok(done)
    }

    fn answer(&mut self, request: &Seen) -> Reply {
        let body = if request.body.is_empty() {
            Value::Null
        } else {
            request.json()
        };
        let path = request
            .path
            .replace("/api/courier", "")
            .replace(&self.job_id, "{job}");
        let call = format!("{} {path}", request.method);
        let stop = format!("/stops/stop-{}", self.next);
        let here = body["riderId"] == json!(self.rider_id)
            && body["location"]["lat"].as_f64() == Some(lat(self.next));
        let conflict = || api_error(409, "STOP_TRANSITION_CONFLICT", json!({}));
        let example = |name: &str| ok((self.examples)(name));
        match call.as_str() {
            "GET /me" => example("getCourierAccount"),
            "POST /practice/jobs" => example("createPracticeJob"),
            "GET /jobs/requests" => example("listJobRequests"),
            "POST /jobs/{job}/accept" => {
                self.taken = body["riderId"] == json!(self.rider_id);
                ok(json!({ "status": "ASSIGNED", "payBy": null, "job": null }))
            }
            "GET /jobs/{job}" if self.taken => ok(self.job()),
            "GET /practice/events" => example("listPracticeEvents"),
            "POST /practice/jobs/{job}/events" => {
                if self.arrived && self.next == 0 && body["event"] == "sender_confirms_pickup" {
                    self.next += 1;
                    self.arrived = false;
                    example("playPracticeEvent")
                } else {
                    conflict()
                }
            }
            _ if call == format!("POST {stop}/arrive") => {
                self.arrived = here;
                if here {
                    example("arriveAtStop")
                } else {
                    api_error(422, "TOO_FAR_FROM_STOP", json!({}))
                }
            }
            _ if call == format!("GET {stop}/pickup-code") => {
                if self.arrived {
                    example("getPickupCode")
                } else {
                    conflict()
                }
            }
            _ if call == format!("POST {stop}/complete") => {
                if self.arrived && here && self.next > 0 && body["code"] == "0482" {
                    self.finish()
                } else {
                    conflict()
                }
            }
            _ => api_error(404, "JOB_NOT_FOUND", json!({})),
        }
    }
}

async fn start(base_url: String, scenario: &'static str) -> Output {
    tokio::task::spawn_blocking(move || {
        std::process::Command::new(env!("CARGO"))
            .args([
                "run",
                "--quiet",
                "--offline",
                "--example",
                "courier_practice_job",
                "--",
                scenario,
            ])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .env("WAYSDROP_COURIER_KEY", TEST_KEY)
            .env("WAYSDROP_COURIER_BASE_URL", base_url)
            .output()
            .expect("cargo runs")
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn the_example_runs_a_whole_job_and_shows_no_code_or_key() {
    for (scenario, drops) in [("simple", 1), ("three_drops", 3)] {
        let practice = Mutex::new(Practice::new(drops));
        let server = stub(move |request, _| practice.lock().unwrap().answer(request)).await;
        let output = start(server.base_url.clone(), scenario).await;
        let out = String::from_utf8_lossy(&output.stdout).into_owned();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{scenario}: {out}{errors}");
        assert!(out.contains("PICKUP 1 done"), "{out}");
        let done = out
            .lines()
            .filter(|l| l.starts_with("DROPOFF ") && l.ends_with(" done"))
            .count();
        assert_eq!(done, drops, "{out}");
        assert!(out.contains("The job is DELIVERED"), "{out}");
        assert!(out.lines().any(|l| l.starts_with("Events: job.")), "{out}");
        for secret in ["0482", TEST_KEY] {
            assert!(!out.contains(secret) && !errors.contains(secret));
        }
        let asked: Value = server
            .requests()
            .iter()
            .find(|r| r.path.ends_with("/practice/jobs"))
            .unwrap()
            .json();
        assert_eq!(asked, json!({ "scenario": scenario }));
    }
}

#[tokio::test]
async fn the_example_says_what_to_do_when_a_call_fails() {
    let server = stub(|_, _| api_error(401, "API_KEY_REVOKED", json!({}))).await;
    let output = start(server.base_url.clone(), "simple").await;
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(
        errors.contains(
            "get_courier_account: Words about API_KEY_REVOKED. (API_KEY_REVOKED)\n\
             What to do about API_KEY_REVOKED."
        ),
        "{errors}"
    );
    assert!(!errors.contains(TEST_KEY));
}
