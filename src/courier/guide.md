## Courier API (run a courier company)

For companies whose riders deliver on Waysdrop: get job requests, accept them, choose the rider, finish each stop. It is its own module, `waysdrop::courier`, with its own client and its own key. Nothing here uses the Partner API client. It needs the `async` feature, which is on by default.

```rust,no_run
use waysdrop::courier::{CourierClient, CourierError};

async fn hello() -> Result<(), CourierError> {
    let key = std::env::var("WAYSDROP_COURIER_KEY").unwrap_or_default();
    let courier = CourierClient::new(key)?;

    let account = courier.get_courier_account().await?;
    println!("{}, live: {}", account.company.name, account.livemode);
    Ok(())
}
```

The company's owner makes the key on the courier website, under **API**. **The key decides everything:** `wsc_test_…` works with practice jobs, `wsc_live_…` with real ones. Going live means changing the key, nothing else. Keep it on your server. The client never prints it.

| Setting       | Default                    | Meaning                                                                        |
| ------------- | -------------------------- | ------------------------------------------------------------------------------ |
| the key       | required                   | Your courier key                                                               |
| `timeout`     | 30 seconds                 | How long one try may take                                                      |
| `max_retries` | `2`                        | How often a call is sent again, when that is safe (see the retries table below) |
| `base_url`    | `https://api.waysdrop.com` | Another address, for example your own test server                              |

`CourierClient::new(key)` takes the defaults. To change one: `CourierClient::new(CourierClientOptions::new(key).max_retries(0))`.

### One rule for every method

A method has the name of the API's operation (in snake case), and takes: **the ids in the path, then the body or the filters.** So when a guide or an error says "use `getPickupCode`", the method is `get_pickup_code`. It returns a call: add options, then `.await` it for the answer's `data`. Your editor shows what each method and field means.

| Work     | Methods                                                                                                                              |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Your key | `get_courier_account`                                                                                                                |
| Jobs     | `list_job_requests`, `accept_job`, `decline_job`, `assign_job`, `list_jobs`, `get_job`                                               |
| Stops    | `start_stop`, `arrive_at_stop`, `get_pickup_code`, `upload_proof`, `complete_stop`, `fail_stop`                                      |
| Riders   | `list_riders`, `invite_rider`, `get_rider`, `update_rider`, `remove_rider`, `send_rider_locations`                                   |
| Vehicles | `list_vehicle_types`, `upload_vehicle_photo`, `add_vehicle`, `list_vehicles`, `get_vehicle`, `update_vehicle`, `remove_vehicle`      |
| Practice | `create_practice_job`, `play_practice_event`, `list_practice_events`                                                                 |

Options, on every call: `.timeout(..)` and `.correlation_id(..)` (your own id for the call). Writes also take `.idempotency_key(..)`. To stop a call, drop its future (for example with `tokio::time::timeout` or `tokio::select!`): that also ends the waits between tries.

Request bodies and filters are built with `new(..)` (what the API requires) and one method for each optional field, so a new optional field never breaks your code. Money is text in the smallest unit (`amount_minor`), never a float.

### Run a practice job

With a test key you can do the whole flow alone. Nobody is rung and no money moves.

```rust,no_run
use waysdrop::courier::*;

async fn practice(courier: &CourierClient) -> Result<(), CourierError> {
    let job_id = courier
        .create_practice_job(CreatePracticeJobRequest::new(PracticeScenario::Simple))
        .await?
        .job_id;

    // The request, with the riders who can take it.
    let answer = courier.get_job(&job_id).await?;
    let Some(offer) = answer.as_request().and_then(|request| request.offers.first()) else {
        return Ok(()); // already accepted, or nobody can take it
    };
    let rider_id = offer.rider_id.clone();
    courier.accept_job(&job_id, AcceptJobRequest::new(&rider_id)).await?;

    // Now it is a job, with addresses, and `next_stop_id` to work on.
    let answer = courier.get_job(&job_id).await?;
    if let Some(job) = answer.as_job() {
        if let (Some(stop_id), Some(practice)) = (&job.next_stop_id, &job.practice) {
            let location = RiderLocation::from(&practice.stand_here);
            courier
                .arrive_at_stop(stop_id, ArriveAtStopRequest::new(&rider_id, location))
                .await?;
        }
    }
    Ok(())
}
```

[`examples/courier_practice_job.rs`](https://github.com/WaysdropHQ/waysdrop-rust-sdk/blob/main/examples/courier_practice_job.rs) goes on to the end: the pickup code, every drop-off, and the events your system would get. Run it with `cargo run --example courier_practice_job`, with your test key in `WAYSDROP_COURIER_KEY`.

### Lists

A list can be read in two ways:

```rust,no_run
use waysdrop::courier::{CourierClient, CourierError, JobState, ListJobsQuery};

async fn lists(courier: &CourierClient) -> Result<(), CourierError> {
    // Every item. The next page is fetched when you get there.
    let mut jobs = courier.list_jobs(ListJobsQuery::default().state(JobState::Past)).items();
    while let Some(job) = jobs.next().await {
        let job = job?;
        println!("{} {}", job.id, job.status);
    }

    // One page.
    let page = courier.list_jobs(ListJobsQuery::default().limit(50)).await?;
    let next = page.page.next_cursor; // None on the last page
    Ok(())
}
```

Pass `None` for no filters: `courier.list_riders(None)`.

### Photos

A `CourierFile` is bytes (`CourierFile::bytes`), a stream (`CourierFile::reader`, any tokio `AsyncRead`) or a path (`CourierFile::path`). JPG, PNG, WebP or AVIF, up to 9 MB. The file's own name is not sent.

```rust,no_run
use waysdrop::courier::*;

async fn hand_over(
    courier: &CourierClient,
    rider_id: &str,
    stop_id: &str,
    location: RiderLocation,
    code: &str,
) -> Result<(), CourierError> {
    let photo = CourierFile::path(std::path::Path::new("handover.jpg"));
    let proof = courier
        .upload_proof(UploadProofRequest::new(rider_id, stop_id, ProofKind::Photo, photo))
        .await?;
    let done = CompleteStopRequest::new(rider_id, location).code(code).proof_ids([proof.id]);
    courier.complete_stop(stop_id, done).await?;
    Ok(())
}
```

A plain string is not a file, on purpose: a path that comes from someone else could read any file on your server.

### Retries and idempotency

Every write is sent with an `Idempotency-Key`, so Waysdrop never does it twice. The client makes one for each call and uses the same one when it tries again.

| What happened                                                           | Sent again?                                                                      |
| ----------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| No connection, or no answer in time                                     | Yes                                                                              |
| `429`, or `SERVICE_BUSY`                                                | Yes                                                                              |
| `INTERNAL_ERROR`, or a `500`, `502`, `503` or `504` from a proxy        | Yes                                                                              |
| `IDEMPOTENCY_REQUEST_IN_PROGRESS`: the first try is still being handled | Yes                                                                              |
| Anything else                                                           | No. That includes `CODE_UNAVAILABLE`: the receiver has a new code, so ask for it |

The wait is `Retry-After` (or half a second), doubled each time, at most a minute, plus a random part of a second. If `Retry-After` is over a minute, you get the error at once.

To be able to repeat an action after your program restarts, or after you stopped the call, make the key yourself and save it first:

```rust,no_run
use waysdrop::courier::{AcceptJobRequest, CourierClient, CourierError};

async fn accept(
    courier: &CourierClient,
    job_id: &str,
    rider_id: &str,
    saved_key: &str, // for example a UUID you saved with the action
) -> Result<(), CourierError> {
    courier
        .accept_job(job_id, AcceptJobRequest::new(rider_id))
        .idempotency_key(saved_key)
        .await?;
    Ok(())
}
```

A failed write has the key it used in `idempotency_key`. When a call still fails after its retries, send the same call with that key later.

`send_rider_locations` has no key: sending a position twice does no harm. Send `captured_at`, so a late one is not taken for a new one.

### When a call fails

Every failure is a `CourierError`. Match on `code`, never on `message`:

```rust,no_run
use waysdrop::courier::{CompleteStopRequest, CourierClient, CourierError, CourierErrorCode};

async fn complete(courier: &CourierClient, stop_id: &str, body: CompleteStopRequest) {
    match courier.complete_stop(stop_id, body).await {
        Ok(result) => println!("next stop: {:?}", result.job.next_stop_id),
        Err(CourierError::Failed(failure)) if failure.code == CourierErrorCode::CodeInvalid => {
            println!("wrong code, tries left: {:?}", failure.details.attempts_left());
        }
        Err(CourierError::Failed(failure)) => {
            eprintln!("{} {} {:?}", failure.code, failure.next_step, failure.correlation_id);
        }
        // Nothing was sent: an argument is wrong.
        Err(error) => eprintln!("{error}"),
    }
}
```

| Field                 | Meaning                                                                             |
| --------------------- | ----------------------------------------------------------------------------------- |
| `code`                | The stable name. `COURIER_ERRORS` lists them all, with what each means              |
| `message`             | What went wrong, for people                                                         |
| `next_step`           | What to do now                                                                      |
| `status_code`         | The HTTP status. `None` when there was no answer                                    |
| `details`             | More for your code, such as `errors()` (each wrong field) or `attempts_left()`      |
| `correlation_id`      | The id of this call. Log it, and send it to support                                 |
| `retry_after_seconds` | How long to wait, when Waysdrop said so                                             |
| `idempotency_key`     | The key of this write, to send the same action again                                |
| `operation`           | The method you called                                                               |

Three codes come from the SDK itself: `CONNECTION_FAILED`, `REQUEST_TIMED_OUT` and `UNEXPECTED_RESPONSE` (something else answered, such as a proxy). A mistake in the call, such as an empty id, is `CourierError::InvalidArgument`, and nothing is sent. An error never contains your key.

**New values can appear.** A newer API can send a state, code or event this version does not know. Enums you receive have `Unknown(String)`, so always have a `_` arm.

### Webhooks

`construct_courier_event` checks the signature and gives you the event. It needs no API key. Give it the body's bytes exactly as they arrived, not parsed JSON. Anybody can post to your address, so have your server stop reading a body at 1 MB.

```rust,no_run
use waysdrop::courier::{construct_courier_event, CourierEventObject, VerifyWebhookV2Options};

/// Returns the status to answer with. `signature` is the `Waysdrop-Signature` header.
fn receive(raw_body: &[u8], signature: Option<&str>, secret: &str, old_secret: &str) -> u16 {
    // `old_secret` only while you replace the secret; empty otherwise.
    let secrets = [secret, old_secret];
    let options = VerifyWebhookV2Options::default();
    let Ok(event) = construct_courier_event(raw_body, signature, &secrets, options) else {
        return 400;
    };
    // Save `event.id` first: the same event can come twice.
    match &event.data.object {
        CourierEventObject::JobRequested(job) => println!("offer {} to riders", job.id),
        CourierEventObject::JobCancelled(job) => println!("stop work on {}", job.id),
        _ => {} // the other types, `ping`, or a type from a newer API: nothing to do
    }
    200 // within 10 seconds, then do the work
}
```

There are ten typed events (`COURIER_EVENT_TYPES`), `ping` included, and `event.data.object` has that type's fields. Events carry ids and states, never customer details: read the job with `get_job` and work with that. A message more than 5 minutes old is refused.

The test button on the courier website sends `ping`. It is not about a job, and from a live address its `livemode` is `true`: answer 2xx and do nothing else. A type this version does not know still comes through, as `CourierEventObject::Unknown`.
