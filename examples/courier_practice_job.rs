//! One practice job, from request to delivered. It rings nobody and moves no money. You need a
//! test key: the company's owner makes one on the courier website, under API.
//!
//! ```bash
//! export WAYSDROP_COURIER_KEY="wsc_test_..."
//! cargo run --example courier_practice_job               # one drop-off
//! cargo run --example courier_practice_job three_drops   # three of them
//! ```

use std::process::ExitCode;

use waysdrop::courier::{
    AcceptJobRequest, AcceptStatus, ArriveAtStopRequest, CompleteStopRequest, CourierClient,
    CourierClientOptions, CourierError, CreatePracticeJobRequest, GetPickupCodeQuery, Job,
    JobRequest, JobStop, PlayPracticeEventRequest, PracticeEvent, PracticeScenario, RiderLocation,
    StopKind,
};

type Failure = Box<dyn std::error::Error>;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let scenario = match std::env::args().nth(1).as_deref() {
        None | Some("simple") => PracticeScenario::Simple,
        Some("three_drops") => PracticeScenario::ThreeDrops,
        Some(_) => {
            eprintln!("The scenario is `simple` or `three_drops`.");
            return ExitCode::FAILURE;
        }
    };
    match run(scenario).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&error);
            ExitCode::FAILURE
        }
    }
}

/// What to log when a call did not work. It has no key and no code in it.
fn report(error: &Failure) {
    let failure = error
        .downcast_ref::<CourierError>()
        .and_then(CourierError::failure);
    match failure {
        Some(failure) => {
            eprintln!(
                "{}: {} ({})",
                failure.operation, failure.message, failure.code
            );
            eprintln!("{}", failure.next_step);
            if let Some(id) = &failure.correlation_id {
                eprintln!("For support: {id}");
            }
        }
        None => eprintln!("{error}"),
    }
}

async fn run(scenario: PracticeScenario) -> Result<(), Failure> {
    let key = std::env::var("WAYSDROP_COURIER_KEY").unwrap_or_default();
    let mut options = CourierClientOptions::new(key);
    // Leave it out: only for a test server of your own.
    if let Ok(base_url) = std::env::var("WAYSDROP_COURIER_BASE_URL") {
        options = options.base_url(base_url);
    }
    let courier = CourierClient::new(options)?;

    let account = courier.get_courier_account().await?;
    if account.livemode {
        return Err("This is a live key. Use a test key here.".into());
    }
    println!("Hello, {}", account.company.name);

    // 1. A customer books a delivery. In real life you hear it from `job.requested`.
    let created = courier
        .create_practice_job(CreatePracticeJobRequest::new(scenario))
        .await?;
    let job_id = created.job_id;

    // 2. Find the request, and a rider who can take it.
    let request = find_request(&courier, &job_id).await?;
    let offer = request.offers.first().ok_or("No rider can take it.")?;
    println!(
        "A request, for {} {} (in the smallest unit)",
        request.pay.amount_minor, request.pay.currency
    );

    // 3. Accept it for that rider.
    let accepted = courier
        .accept_job(&job_id, AcceptJobRequest::new(&offer.rider_id))
        .await?;
    if accepted.status != AcceptStatus::Assigned {
        return Err(format!("Now {}: the customer has to pay first.", accepted.status).into());
    }
    println!(
        "{} has the job",
        offer.rider_name.as_deref().unwrap_or("Your rider")
    );

    // 4. Run it, stop by stop. `next_stop_id` is `None` when the job is over.
    let job = loop {
        let answer = courier.get_job(&job_id).await?;
        let job = answer
            .as_job()
            .ok_or("The job is not yours any more.")?
            .clone();
        let Some(next) = &job.next_stop_id else {
            break job;
        };
        let stop = job
            .stops
            .iter()
            .find(|stop| &stop.id == next)
            .ok_or("The stop is gone.")?;
        run_stop(&courier, &job, stop).await?;
        println!("{} {} done", stop.kind, stop.position.unwrap_or_default());
    };
    println!("The job is {}", job.status);

    // 5. What your webhook address would have received, oldest first.
    let events = courier.list_practice_events().await?;
    let ours: Vec<&str> = events
        .items
        .iter()
        .rev()
        .filter(|event| event.data.object.id() == job_id)
        .map(|event| event.event_type.as_str())
        .collect();
    println!("Events: {}", ours.join(", "));
    Ok(())
}

async fn find_request(courier: &CourierClient, job_id: &str) -> Result<JobRequest, Failure> {
    let mut requests = courier.list_job_requests(None).items();
    while let Some(request) = requests.next().await {
        let request = request?;
        if request.id == job_id {
            return Ok(request);
        }
    }
    Err("The request is gone already. Run this again.".into())
}

async fn run_stop(courier: &CourierClient, job: &Job, stop: &JobStop) -> Result<(), Failure> {
    let rider_id = job.rider_id.as_deref().ok_or("No rider has the job.")?;
    let practice = job.practice.as_ref().ok_or("This is not a practice job.")?;
    // In real life: where the rider's phone says they are.
    let location = RiderLocation::from(&practice.stand_here);
    courier
        .arrive_at_stop(
            &stop.id,
            ArriveAtStopRequest::new(rider_id, location.clone()),
        )
        .await?;

    if stop.kind == StopKind::Pickup && stop.code_required {
        // The rider shows this code, and the sender confirms it. Never log it.
        courier
            .get_pickup_code(&stop.id, GetPickupCodeQuery::new(rider_id))
            .await?;
        courier
            .play_practice_event(
                &job.id,
                PlayPracticeEventRequest::new(PracticeEvent::SenderConfirmsPickup),
            )
            .await?;
        return Ok(());
    }
    // At a drop-off the receiver tells the rider their code.
    let mut done = CompleteStopRequest::new(rider_id, location);
    if stop.code_required {
        done = done.code(&practice.dropoff_code);
    }
    courier.complete_stop(&stop.id, done).await?;
    Ok(())
}
