// Made by contract/generate.rs from the API contract. Do not edit:
// run `cargo run --manifest-path contract/Cargo.toml`.

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::http::{route, Body, CourierCall, CourierWrite};
use super::{CourierClient, CourierErrorInfo, CourierEvent, CourierFile, CourierList, JobOrRequest};

open_enum! {
    /// The stable name of a problem (`details.code`). New codes can appear: they arrive as
    /// `Unknown`, and then `status_code` says what kind of problem it is.
    CourierErrorCode {
        /// 409. Someone else was first.
        ///
        /// Drop the request. With `details.reason`: `PAYMENT_PENDING` means another courier accepted and the customer is paying, so it may open again; `UNPAID` means the request changed, so read it again. Null: it is gone.
        AlreadyAssigned = "ALREADY_ASSIGNED",
        /// 401. The key is past its end date.
        ///
        /// Make a new one.
        ApiKeyExpired = "API_KEY_EXPIRED",
        /// 401. We do not know this key.
        ///
        /// Check it, or make a new one.
        ApiKeyInvalid = "API_KEY_INVALID",
        /// 401. The key was in the web address, where servers and browsers save it.
        ///
        /// Replace the key, then send the new one in the header.
        ApiKeyInUrl = "API_KEY_IN_URL",
        /// 403. The call came from an address that is not on the key's list.
        ///
        /// The owner adds the address, or removes the list.
        ApiKeyIpNotAllowed = "API_KEY_IP_NOT_ALLOWED",
        /// 401. This is not a whole key: cut short, or with a space in it.
        ///
        /// Copy it again. `details` has both lengths.
        ApiKeyMalformed = "API_KEY_MALFORMED",
        /// 401. No key was sent.
        ///
        /// Send it in the `api-key` header.
        ApiKeyMissing = "API_KEY_MISSING",
        /// 401. The key was switched off for good.
        ///
        /// Make a new one.
        ApiKeyRevoked = "API_KEY_REVOKED",
        /// 403. The key lacks the permission named in `x-scope`.
        ///
        /// Ask the owner to add `details.scope` to the key on the courier website, under API.
        ApiKeyScopeRequired = "API_KEY_SCOPE_REQUIRED",
        /// 401. The key was made for another Waysdrop system.
        ///
        /// Check the address and the key.
        ApiKeyWrongEnvironment = "API_KEY_WRONG_ENVIRONMENT",
        /// 401. The key was sent in `Authorization`.
        ///
        /// Move it to the `api-key` header.
        ApiKeyWrongHeader = "API_KEY_WRONG_HEADER",
        /// 401. This is a merchant key (`wsp_`).
        ///
        /// Make a courier key on the courier website.
        ApiKeyWrongType = "API_KEY_WRONG_TYPE",
        /// 422. The code is missing or wrong.
        ///
        /// Ask the receiver again. `details.attemptsLeft` tries are left (null when no code was sent).
        CodeInvalid = "CODE_INVALID",
        /// 423. Too many wrong codes for this stop.
        ///
        /// Wait `details.retryAfterSeconds` seconds, then ask the receiver for their newest code.
        CodeLocked = "CODE_LOCKED",
        /// 409. The receiver had no working code, so a new one was just sent.
        ///
        /// Ask the receiver for the new code and send it. Don't send the same code again.
        CodeUnavailable = "CODE_UNAVAILABLE",
        /// 409. This pickup is finished by the sender confirming the rider's code, not by this call.
        ///
        /// Show the code from `get_pickup_code`, or send `photoFallback` if nobody can confirm.
        CollectionConfirmRequired = "COLLECTION_CONFIRM_REQUIRED",
        /// 403. The company is paused, suspended, closed or, for a live key, no longer verified.
        ///
        /// The owner must contact Waysdrop support.
        CompanyNotActive = "COMPANY_NOT_ACTIVE",
        /// 400. The `Idempotency-Key` has a wrong format.
        ///
        /// Use 1 to 255 letters, digits, `_`, `.`, `:` or `-`. A UUID is best.
        IdempotencyKeyInvalid = "IDEMPOTENCY_KEY_INVALID",
        /// 400. The `Idempotency-Key` header is missing.
        ///
        /// Add it, with a new value for each action.
        IdempotencyKeyRequired = "IDEMPOTENCY_KEY_REQUIRED",
        /// 409. This key was used for a different request.
        ///
        /// Use a new key for a new action.
        IdempotencyKeyReused = "IDEMPOTENCY_KEY_REUSED",
        /// 409. The first call with this key is still running.
        ///
        /// Wait for `Retry-After`, then send the same request with the same key.
        IdempotencyRequestInProgress = "IDEMPOTENCY_REQUEST_IN_PROGRESS",
        /// 409. The action was done, but its answer was not kept.
        ///
        /// Read the job, rider or vehicle. Do not send the action again.
        IdempotencyResponseUnavailable = "IDEMPOTENCY_RESPONSE_UNAVAILABLE",
        /// 500. Something broke on our side.
        ///
        /// Try again with the same `Idempotency-Key`, more slowly each time. If it stays, send us the `correlationId`.
        InternalError = "INTERNAL_ERROR",
        /// 400. The `cursor` is not one we gave for this list.
        ///
        /// Start again without a cursor.
        InvalidCursor = "INVALID_CURSOR",
        /// 409. A package was already collected.
        ///
        /// The riders hand the job over in the Waysdrop app.
        JobAlreadyCollected = "JOB_ALREADY_COLLECTED",
        /// 409. The job is over.
        ///
        /// Nothing to do.
        JobNotActive = "JOB_NOT_ACTIVE",
        /// 404. No request or job of yours has this id.
        ///
        /// Check the id. The request may have ended, or the job may have left your company.
        JobNotFound = "JOB_NOT_FOUND",
        /// 409. Another rider has the job now.
        ///
        /// Read the job, then decide again. `details.riderId` has it now.
        JobRiderChanged = "JOB_RIDER_CHANGED",
        /// 404. This rider has no open offer on the job.
        ///
        /// Read the request again: another rider may have one. `details.reason` can be `COURIER_BUSY` (has a job) or `COURIER_UNAVAILABLE` (cannot take jobs now).
        OfferNotFound = "OFFER_NOT_FOUND",
        /// 409. The job goes through a sorting centre.
        ///
        /// Run it in the Waysdrop app.
        OnSortingRoute = "ON_SORTING_ROUTE",
        /// 409. The receiver has not paid yet.
        ///
        /// Ask them to pay with their own link. Try again when `collect.status` is `PAID`.
        PodUnpaid = "POD_UNPAID",
        /// 409. This cannot happen to the practice job in its current state.
        ///
        /// Read the job, then choose an event that fits.
        PracticeEventNotPossible = "PRACTICE_EVENT_NOT_POSSIBLE",
        /// 409. This stop already has 5 unused proofs.
        ///
        /// Use the ones you have, or wait until they expire.
        ProofLimitReached = "PROOF_LIMIT_REACHED",
        /// 404. A proof is unknown, used, older than 24 hours, or for another stop or rider.
        ///
        /// Upload it again with `upload_proof`.
        ProofNotFound = "PROOF_NOT_FOUND",
        /// 409. There is no code to show now.
        ///
        /// See `details.reason`: `NOT_ARRIVED` (arrive first), `NOT_READY` (wait), `ALREADY_COLLECTED` or `FINISHED` (read the job), `NO_PROOF_NEEDED` (call `complete_stop`).
        QrNotCollectable = "QR_NOT_COLLECTABLE",
        /// 429. Too many calls. `details.limit` names the limit.
        ///
        /// Wait `Retry-After` seconds, then double the wait each time it happens again.
        RateLimited = "RATE_LIMITED",
        /// 409. This rider is already on your team.
        ///
        /// Find them with `list_riders`.
        RiderAlreadyOnTeam = "RIDER_ALREADY_ON_TEAM",
        /// 400. No `phone` or `email` was sent.
        ///
        /// Send at least one.
        RiderContactRequired = "RIDER_CONTACT_REQUIRED",
        /// 409. The rider has a job.
        ///
        /// Finish it, or move it with `assign_job`, then try again.
        RiderHasActiveJob = "RIDER_HAS_ACTIVE_JOB",
        /// 409. This is the company owner.
        ///
        /// The owner cannot be invited, changed or removed.
        RiderIsOwner = "RIDER_IS_OWNER",
        /// 422. This rider cannot take the job or vehicle.
        ///
        /// See `details.reason` (`RiderIneligibleReason`) and fix it, or choose another rider.
        RiderNotEligible = "RIDER_NOT_ELIGIBLE",
        /// 404. No rider of yours has this id.
        ///
        /// Use an `id` from `list_riders`. An invited rider has none until they accept.
        RiderNotFound = "RIDER_NOT_FOUND",
        /// 403. The call came from a web page, where anyone can copy the key.
        ///
        /// Call from your server, and replace this key.
        SecretKeyInBrowser = "SECRET_KEY_IN_BROWSER",
        /// 503. We cannot take this call right now. Reads often still work; in maintenance nothing does.
        ///
        /// Wait `Retry-After` seconds, then send the same request again (with the same `Idempotency-Key`, on the calls that take one). Nothing was done.
        ServiceBusy = "SERVICE_BUSY",
        /// 400. A value cannot be used here, for example an old `location.capturedAt`, or a `code` at a pickup.
        ///
        /// Fix the field in `details.field`.
        StopsInvalidInput = "STOPS_INVALID_INPUT",
        /// 404. No such stop, or this rider does not have its job.
        ///
        /// Read the job: check `riderId` and the stop ids.
        StopNotFound = "STOP_NOT_FOUND",
        /// 409. Another stop comes first.
        ///
        /// Work on the job's `nextStopId`.
        StopOutOfOrder = "STOP_OUT_OF_ORDER",
        /// 409. The stop cannot do this in its current state.
        ///
        /// Read the job and look at the `actions` of the stop. `details.refusal`, `details.canFailAt` or `details.graceEndsAt` can say more.
        StopTransitionConflict = "STOP_TRANSITION_CONFLICT",
        /// 403. Practice calls need a test key.
        ///
        /// Use a key that starts with `wsc_test_`.
        TestKeyRequired = "TEST_KEY_REQUIRED",
        /// 422. The rider is not at the stop, as far as we can tell.
        ///
        /// Send a fresh location when they are within 300 m. `details.reason`: `TOO_FAR` (`details.distanceM` says how far), or `NOT_USED` (we could not trust this location).
        TooFarFromStop = "TOO_FAR_FROM_STOP",
        /// 409. The riders are handing the job over in the app.
        ///
        /// Wait until they finish or cancel it.
        TransferInProgress = "TRANSFER_IN_PROGRESS",
        /// 415. HEIC photos are not accepted.
        ///
        /// Convert the photo to JPG and send it again.
        UploadHeicUnsupported = "UPLOAD_HEIC_UNSUPPORTED",
        /// 415. The file is not a JPG, PNG, WebP or AVIF image.
        ///
        /// Send a different file.
        UploadNotAnImage = "UPLOAD_NOT_AN_IMAGE",
        /// 413. The file is over 9 MB.
        ///
        /// Make it smaller and send it again.
        UploadTooLarge = "UPLOAD_TOO_LARGE",
        /// 400. The request has a missing, wrong or unknown field.
        ///
        /// Fix each field listed in `details.errors`.
        ValidationFailed = "VALIDATION_FAILED",
        /// 409. A vehicle with this registration number or VIN is already on Waysdrop.
        ///
        /// Look for it with `list_vehicles`. If it is not yours, contact support.
        VehicleAlreadyExists = "VEHICLE_ALREADY_EXISTS",
        /// 404. No vehicle of yours has this id.
        ///
        /// Use an `id` from `list_vehicles`.
        VehicleNotFound = "VEHICLE_NOT_FOUND",
        /// 409. The vehicle is on a job.
        ///
        /// Try again when the job is over, or move the job first.
        VehicleOnActiveJob = "VEHICLE_ON_ACTIVE_JOB",
        /// 422. `imageUrl` is not an address we gave you.
        ///
        /// Upload the photo with `upload_vehicle_photo` and use its `imageUrl`.
        VehiclePhotoNotFound = "VEHICLE_PHOTO_NOT_FOUND",
        /// 404. Unknown `typeId`.
        ///
        /// Take one from `list_vehicle_types`.
        VehicleTypeNotFound = "VEHICLE_TYPE_NOT_FOUND",
        /// Made by the SDK: Waysdrop could not be reached.
        ConnectionFailed = "CONNECTION_FAILED",
        /// Made by the SDK: no answer within the time limit.
        RequestTimedOut = "REQUEST_TIMED_OUT",
        /// Made by the SDK: the answer is not the courier API's.
        UnexpectedResponse = "UNEXPECTED_RESPONSE",
    }
}

/// Every error code of the Courier API, with its HTTP status, what it means and what to do.
pub const COURIER_ERRORS: &[CourierErrorInfo] = &[
    CourierErrorInfo { code: CourierErrorCode::AlreadyAssigned, status: 409, meaning: "Someone else was first.", what_to_do: "Drop the request. With `details.reason`: `PAYMENT_PENDING` means another courier accepted and the customer is paying, so it may open again; `UNPAID` means the request changed, so read it again. Null: it is gone." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyExpired, status: 401, meaning: "The key is past its end date.", what_to_do: "Make a new one." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyInvalid, status: 401, meaning: "We do not know this key.", what_to_do: "Check it, or make a new one." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyInUrl, status: 401, meaning: "The key was in the web address, where servers and browsers save it.", what_to_do: "Replace the key, then send the new one in the header." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyIpNotAllowed, status: 403, meaning: "The call came from an address that is not on the key's list.", what_to_do: "The owner adds the address, or removes the list." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyMalformed, status: 401, meaning: "This is not a whole key: cut short, or with a space in it.", what_to_do: "Copy it again. `details` has both lengths." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyMissing, status: 401, meaning: "No key was sent.", what_to_do: "Send it in the `api-key` header." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyRevoked, status: 401, meaning: "The key was switched off for good.", what_to_do: "Make a new one." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyScopeRequired, status: 403, meaning: "The key lacks the permission named in `x-scope`.", what_to_do: "Ask the owner to add `details.scope` to the key on the courier website, under API." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyWrongEnvironment, status: 401, meaning: "The key was made for another Waysdrop system.", what_to_do: "Check the address and the key." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyWrongHeader, status: 401, meaning: "The key was sent in `Authorization`.", what_to_do: "Move it to the `api-key` header." },
    CourierErrorInfo { code: CourierErrorCode::ApiKeyWrongType, status: 401, meaning: "This is a merchant key (`wsp_`).", what_to_do: "Make a courier key on the courier website." },
    CourierErrorInfo { code: CourierErrorCode::CodeInvalid, status: 422, meaning: "The code is missing or wrong.", what_to_do: "Ask the receiver again. `details.attemptsLeft` tries are left (null when no code was sent)." },
    CourierErrorInfo { code: CourierErrorCode::CodeLocked, status: 423, meaning: "Too many wrong codes for this stop.", what_to_do: "Wait `details.retryAfterSeconds` seconds, then ask the receiver for their newest code." },
    CourierErrorInfo { code: CourierErrorCode::CodeUnavailable, status: 409, meaning: "The receiver had no working code, so a new one was just sent.", what_to_do: "Ask the receiver for the new code and send it. Don't send the same code again." },
    CourierErrorInfo { code: CourierErrorCode::CollectionConfirmRequired, status: 409, meaning: "This pickup is finished by the sender confirming the rider's code, not by this call.", what_to_do: "Show the code from `getPickupCode`, or send `photoFallback` if nobody can confirm." },
    CourierErrorInfo { code: CourierErrorCode::CompanyNotActive, status: 403, meaning: "The company is paused, suspended, closed or, for a live key, no longer verified.", what_to_do: "The owner must contact Waysdrop support." },
    CourierErrorInfo { code: CourierErrorCode::IdempotencyKeyInvalid, status: 400, meaning: "The `Idempotency-Key` has a wrong format.", what_to_do: "Use 1 to 255 letters, digits, `_`, `.`, `:` or `-`. A UUID is best." },
    CourierErrorInfo { code: CourierErrorCode::IdempotencyKeyRequired, status: 400, meaning: "The `Idempotency-Key` header is missing.", what_to_do: "Add it, with a new value for each action." },
    CourierErrorInfo { code: CourierErrorCode::IdempotencyKeyReused, status: 409, meaning: "This key was used for a different request.", what_to_do: "Use a new key for a new action." },
    CourierErrorInfo { code: CourierErrorCode::IdempotencyRequestInProgress, status: 409, meaning: "The first call with this key is still running.", what_to_do: "Wait for `Retry-After`, then send the same request with the same key." },
    CourierErrorInfo { code: CourierErrorCode::IdempotencyResponseUnavailable, status: 409, meaning: "The action was done, but its answer was not kept.", what_to_do: "Read the job, rider or vehicle. Do not send the action again." },
    CourierErrorInfo { code: CourierErrorCode::InternalError, status: 500, meaning: "Something broke on our side.", what_to_do: "Try again with the same `Idempotency-Key`, more slowly each time. If it stays, send us the `correlationId`." },
    CourierErrorInfo { code: CourierErrorCode::InvalidCursor, status: 400, meaning: "The `cursor` is not one we gave for this list.", what_to_do: "Start again without a cursor." },
    CourierErrorInfo { code: CourierErrorCode::JobAlreadyCollected, status: 409, meaning: "A package was already collected.", what_to_do: "The riders hand the job over in the Waysdrop app." },
    CourierErrorInfo { code: CourierErrorCode::JobNotActive, status: 409, meaning: "The job is over.", what_to_do: "Nothing to do." },
    CourierErrorInfo { code: CourierErrorCode::JobNotFound, status: 404, meaning: "No request or job of yours has this id.", what_to_do: "Check the id. The request may have ended, or the job may have left your company." },
    CourierErrorInfo { code: CourierErrorCode::JobRiderChanged, status: 409, meaning: "Another rider has the job now.", what_to_do: "Read the job, then decide again. `details.riderId` has it now." },
    CourierErrorInfo { code: CourierErrorCode::OfferNotFound, status: 404, meaning: "This rider has no open offer on the job.", what_to_do: "Read the request again: another rider may have one. `details.reason` can be `COURIER_BUSY` (has a job) or `COURIER_UNAVAILABLE` (cannot take jobs now)." },
    CourierErrorInfo { code: CourierErrorCode::OnSortingRoute, status: 409, meaning: "The job goes through a sorting centre.", what_to_do: "Run it in the Waysdrop app." },
    CourierErrorInfo { code: CourierErrorCode::PodUnpaid, status: 409, meaning: "The receiver has not paid yet.", what_to_do: "Ask them to pay with their own link. Try again when `collect.status` is `PAID`." },
    CourierErrorInfo { code: CourierErrorCode::PracticeEventNotPossible, status: 409, meaning: "This cannot happen to the practice job in its current state.", what_to_do: "Read the job, then choose an event that fits." },
    CourierErrorInfo { code: CourierErrorCode::ProofLimitReached, status: 409, meaning: "This stop already has 5 unused proofs.", what_to_do: "Use the ones you have, or wait until they expire." },
    CourierErrorInfo { code: CourierErrorCode::ProofNotFound, status: 404, meaning: "A proof is unknown, used, older than 24 hours, or for another stop or rider.", what_to_do: "Upload it again with `uploadProof`." },
    CourierErrorInfo { code: CourierErrorCode::QrNotCollectable, status: 409, meaning: "There is no code to show now.", what_to_do: "See `details.reason`: `NOT_ARRIVED` (arrive first), `NOT_READY` (wait), `ALREADY_COLLECTED` or `FINISHED` (read the job), `NO_PROOF_NEEDED` (call `completeStop`)." },
    CourierErrorInfo { code: CourierErrorCode::RateLimited, status: 429, meaning: "Too many calls. `details.limit` names the limit.", what_to_do: "Wait `Retry-After` seconds, then double the wait each time it happens again." },
    CourierErrorInfo { code: CourierErrorCode::RiderAlreadyOnTeam, status: 409, meaning: "This rider is already on your team.", what_to_do: "Find them with `listRiders`." },
    CourierErrorInfo { code: CourierErrorCode::RiderContactRequired, status: 400, meaning: "No `phone` or `email` was sent.", what_to_do: "Send at least one." },
    CourierErrorInfo { code: CourierErrorCode::RiderHasActiveJob, status: 409, meaning: "The rider has a job.", what_to_do: "Finish it, or move it with `assignJob`, then try again." },
    CourierErrorInfo { code: CourierErrorCode::RiderIsOwner, status: 409, meaning: "This is the company owner.", what_to_do: "The owner cannot be invited, changed or removed." },
    CourierErrorInfo { code: CourierErrorCode::RiderNotEligible, status: 422, meaning: "This rider cannot take the job or vehicle.", what_to_do: "See `details.reason` (`RiderIneligibleReason`) and fix it, or choose another rider." },
    CourierErrorInfo { code: CourierErrorCode::RiderNotFound, status: 404, meaning: "No rider of yours has this id.", what_to_do: "Use an `id` from `listRiders`. An invited rider has none until they accept." },
    CourierErrorInfo { code: CourierErrorCode::SecretKeyInBrowser, status: 403, meaning: "The call came from a web page, where anyone can copy the key.", what_to_do: "Call from your server, and replace this key." },
    CourierErrorInfo { code: CourierErrorCode::ServiceBusy, status: 503, meaning: "We cannot take this call right now. Reads often still work; in maintenance nothing does.", what_to_do: "Wait `Retry-After` seconds, then send the same request again (with the same `Idempotency-Key`, on the calls that take one). Nothing was done." },
    CourierErrorInfo { code: CourierErrorCode::StopsInvalidInput, status: 400, meaning: "A value cannot be used here, for example an old `location.capturedAt`, or a `code` at a pickup.", what_to_do: "Fix the field in `details.field`." },
    CourierErrorInfo { code: CourierErrorCode::StopNotFound, status: 404, meaning: "No such stop, or this rider does not have its job.", what_to_do: "Read the job: check `riderId` and the stop ids." },
    CourierErrorInfo { code: CourierErrorCode::StopOutOfOrder, status: 409, meaning: "Another stop comes first.", what_to_do: "Work on the job's `nextStopId`." },
    CourierErrorInfo { code: CourierErrorCode::StopTransitionConflict, status: 409, meaning: "The stop cannot do this in its current state.", what_to_do: "Read the job and look at the `actions` of the stop. `details.refusal`, `details.canFailAt` or `details.graceEndsAt` can say more." },
    CourierErrorInfo { code: CourierErrorCode::TestKeyRequired, status: 403, meaning: "Practice calls need a test key.", what_to_do: "Use a key that starts with `wsc_test_`." },
    CourierErrorInfo { code: CourierErrorCode::TooFarFromStop, status: 422, meaning: "The rider is not at the stop, as far as we can tell.", what_to_do: "Send a fresh location when they are within 300 m. `details.reason`: `TOO_FAR` (`details.distanceM` says how far), or `NOT_USED` (we could not trust this location)." },
    CourierErrorInfo { code: CourierErrorCode::TransferInProgress, status: 409, meaning: "The riders are handing the job over in the app.", what_to_do: "Wait until they finish or cancel it." },
    CourierErrorInfo { code: CourierErrorCode::UploadHeicUnsupported, status: 415, meaning: "HEIC photos are not accepted.", what_to_do: "Convert the photo to JPG and send it again." },
    CourierErrorInfo { code: CourierErrorCode::UploadNotAnImage, status: 415, meaning: "The file is not a JPG, PNG, WebP or AVIF image.", what_to_do: "Send a different file." },
    CourierErrorInfo { code: CourierErrorCode::UploadTooLarge, status: 413, meaning: "The file is over 9 MB.", what_to_do: "Make it smaller and send it again." },
    CourierErrorInfo { code: CourierErrorCode::ValidationFailed, status: 400, meaning: "The request has a missing, wrong or unknown field.", what_to_do: "Fix each field listed in `details.errors`." },
    CourierErrorInfo { code: CourierErrorCode::VehicleAlreadyExists, status: 409, meaning: "A vehicle with this registration number or VIN is already on Waysdrop.", what_to_do: "Look for it with `listVehicles`. If it is not yours, contact support." },
    CourierErrorInfo { code: CourierErrorCode::VehicleNotFound, status: 404, meaning: "No vehicle of yours has this id.", what_to_do: "Use an `id` from `listVehicles`." },
    CourierErrorInfo { code: CourierErrorCode::VehicleOnActiveJob, status: 409, meaning: "The vehicle is on a job.", what_to_do: "Try again when the job is over, or move the job first." },
    CourierErrorInfo { code: CourierErrorCode::VehiclePhotoNotFound, status: 422, meaning: "`imageUrl` is not an address we gave you.", what_to_do: "Upload the photo with `uploadVehiclePhoto` and use its `imageUrl`." },
    CourierErrorInfo { code: CourierErrorCode::VehicleTypeNotFound, status: 404, meaning: "Unknown `typeId`.", what_to_do: "Take one from `listVehicleTypes`." },
];

/// One bad field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FieldError {
    /// Which one, with dots for nesting.
    pub field: String,
    /// What is wrong with it.
    pub message: String,
}

open_enum! {
    /// Why a drop-off cannot be failed yet (`details.refusal`).
    ///
    /// - `NOT_ARRIVED`: arrive first
    /// - `REPORTED_TOO_FAR`: the location you sent is not at the stop
    /// - `NO_LIVE_LOCATION`: we have no position of the rider: send the location again
    /// - `STALE_LIVE_LOCATION`: our last position is over 2 minutes old: send a new one
    /// - `MOCK_LOCATION`: the position is marked as simulated
    /// - `LOW_ACCURACY`: the position is not exact enough (over 100 m)
    /// - `LIVE_TOO_FAR`: our last position is not at the stop
    /// - `WAIT_LONGER`: wait until `details.canFailAt`
    StopFailRefusal {
        /// arrive first
        NotArrived = "NOT_ARRIVED",
        /// the location you sent is not at the stop
        ReportedTooFar = "REPORTED_TOO_FAR",
        /// we have no position of the rider: send the location again
        NoLiveLocation = "NO_LIVE_LOCATION",
        /// our last position is over 2 minutes old: send a new one
        StaleLiveLocation = "STALE_LIVE_LOCATION",
        /// the position is marked as simulated
        MockLocation = "MOCK_LOCATION",
        /// the position is not exact enough (over 100 m)
        LowAccuracy = "LOW_ACCURACY",
        /// our last position is not at the stop
        LiveTooFar = "LIVE_TOO_FAR",
        /// wait until `details.canFailAt`
        WaitLonger = "WAIT_LONGER",
    }
}

open_enum! {
    /// Why a rider cannot take the job or vehicle.
    ///
    /// - `COURIER_BUSY`: has a job already
    /// - `PROFILE_NOT_ACTIVE`: their account is not active
    /// - `ACCOUNT_NOT_IN_GOOD_STANDING`: they or the company are suspended or not verified
    /// - `MATCHING_OFF`: they switched job requests off in the app
    /// - `NO_ELIGIBLE_VEHICLE`: no vehicle that is `AVAILABLE`, not blocked, and of a type the job allows
    /// - `PAPERS_EXPIRED`: a vehicle paper is past its date
    /// - `MISSING_PACKAGE_TYPES`: they do not carry this kind of goods
    /// - `PAY_ON_DELIVERY_OFF`: they cannot take pay-on-delivery jobs
    /// - `NO_LOCATION`: no position yet: call `send_rider_locations`
    /// - `LOCATION_STALE`: their last position is over 24 hours old
    /// - `SENDER_OR_THEIR_ORG`: they are the sender or work for them
    /// - `TOO_MANY_UNPAID`: they accepted as many jobs as allowed that the customers have not paid yet
    /// - `PERMISSION_OFF`: the owner switched this work off for them in Waysdrop
    /// - `OWNS_VEHICLE`: they own a vehicle, so you cannot give them one
    RiderIneligibleReason {
        /// has a job already
        CourierBusy = "COURIER_BUSY",
        /// their account is not active
        ProfileNotActive = "PROFILE_NOT_ACTIVE",
        /// they or the company are suspended or not verified
        AccountNotInGoodStanding = "ACCOUNT_NOT_IN_GOOD_STANDING",
        /// they switched job requests off in the app
        MatchingOff = "MATCHING_OFF",
        /// no vehicle that is `AVAILABLE`, not blocked, and of a type the job allows
        NoEligibleVehicle = "NO_ELIGIBLE_VEHICLE",
        /// a vehicle paper is past its date
        PapersExpired = "PAPERS_EXPIRED",
        /// they do not carry this kind of goods
        MissingPackageTypes = "MISSING_PACKAGE_TYPES",
        /// they cannot take pay-on-delivery jobs
        PayOnDeliveryOff = "PAY_ON_DELIVERY_OFF",
        /// no position yet: call `send_rider_locations`
        NoLocation = "NO_LOCATION",
        /// their last position is over 24 hours old
        LocationStale = "LOCATION_STALE",
        /// they are the sender or work for them
        SenderOrTheirOrg = "SENDER_OR_THEIR_ORG",
        /// they accepted as many jobs as allowed that the customers have not paid yet
        TooManyUnpaid = "TOO_MANY_UNPAID",
        /// the owner switched this work off for them in Waysdrop
        PermissionOff = "PERMISSION_OFF",
        /// they own a vehicle, so you cannot give them one
        OwnsVehicle = "OWNS_VEHICLE",
    }
}

/// Your company.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Company {
    /// The company.
    pub id: String,
    /// Its name on Waysdrop.
    pub name: String,
}

open_enum! {
    /// `test`: practice jobs only. `live`: real jobs.
    KeyMode {
        /// `test`.
        Test = "test",
        /// `live`.
        Live = "live",
    }
}

open_enum! {
    /// What a courier key may do. The owner ticks these when making the key.
    ///
    /// - `jobs:read`: read requests and jobs
    /// - `jobs:respond`: accept, decline and choose the rider
    /// - `jobs:run`: run stops, pickup codes and proofs
    /// - `riders:manage`: read, invite, change and remove riders
    /// - `vehicles:manage`: read, add, change and remove vehicles
    /// - `location:write`: send riders' positions
    CourierScope {
        /// read requests and jobs
        JobsRead = "jobs:read",
        /// accept, decline and choose the rider
        JobsRespond = "jobs:respond",
        /// run stops, pickup codes and proofs
        JobsRun = "jobs:run",
        /// read, invite, change and remove riders
        RidersManage = "riders:manage",
        /// read, add, change and remove vehicles
        VehiclesManage = "vehicles:manage",
        /// send riders' positions
        LocationWrite = "location:write",
    }
}

/// The key you called with. Never the secret itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct KeyInfo {
    /// The name the owner gave it.
    pub name: String,
    /// Its start and end, to tell keys apart.
    pub hint: String,
    /// `test`: practice jobs only. `live`: real jobs.
    pub mode: KeyMode,
    /// What it may do.
    pub scopes: Vec<CourierScope>,
    /// When it stops working. Null: never.
    #[serde(rename = "expiresAt")]
    pub expires_at: Option<String>,
}

open_enum! {
    /// `NOT_REQUESTED`: the owner has not asked for live access, or Waysdrop said no (the courier website shows why, and the owner can ask again). `REQUESTED`: Waysdrop is checking the company. `APPROVED`: the owner can make live keys.
    ///
    /// There are no other values. A company that is paused, suspended, switched off or closed gets 403 `COMPANY_NOT_ACTIVE` on every call, this one included, with test and live keys. An approved company that is no longer verified gets the same 403 with a live key, while a test key still answers `APPROVED`.
    LiveAccess {
        /// `NOT_REQUESTED`.
        NotRequested = "NOT_REQUESTED",
        /// `REQUESTED`.
        Requested = "REQUESTED",
        /// `APPROVED`.
        Approved = "APPROVED",
    }
}

/// The limits in force now. See "Limits" at the top.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Limits {
    /// Calls with this key.
    #[serde(rename = "requestsPerMinute")]
    pub requests_per_minute: i64,
    /// Calls with all keys of the company in this mode.
    #[serde(rename = "companyRequestsPerMinute")]
    pub company_requests_per_minute: i64,
    /// Riders' positions, all keys together.
    #[serde(rename = "positionsPerMinute")]
    pub positions_per_minute: i64,
    /// Riders in one `send_rider_locations` call.
    #[serde(rename = "locationsPerCall")]
    pub locations_per_call: i64,
    /// Invitations.
    #[serde(rename = "riderInvitesPerDay")]
    pub rider_invites_per_day: i64,
    /// Vehicles added.
    #[serde(rename = "newVehiclesPerDay")]
    pub new_vehicles_per_day: i64,
    /// `get_job` answers with customer details.
    #[serde(rename = "jobDetailReadsPerDay")]
    pub job_detail_reads_per_day: i64,
    /// Practice jobs. Test keys only.
    #[serde(rename = "practiceJobsPerDay")]
    pub practice_jobs_per_day: i64,
}

/// The company, this key and the limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CourierAccount {
    /// Your company.
    pub company: Company,
    /// The key you called with. Never the secret itself.
    pub key: KeyInfo,
    /// False with a test key, true with a live one.
    pub livemode: bool,
    /// `NOT_REQUESTED`: the owner has not asked for live access, or Waysdrop said no (the courier website shows why, and the owner can ask again). `REQUESTED`: Waysdrop is checking the company. `APPROVED`: the owner can make live keys.
    ///
    /// There are no other values. A company that is paused, suspended, switched off or closed gets 403 `COMPANY_NOT_ACTIVE` on every call, this one included, with test and live keys. An approved company that is no longer verified gets the same 403 with a live key, while a test key still answers `APPROVED`.
    #[serde(rename = "liveAccess")]
    pub live_access: LiveAccess,
    /// The limits in force now. See "Limits" at the top.
    pub limits: Limits,
}

/// Where you are in a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PageInfo {
    /// The page size used.
    pub limit: i64,
    /// Send it as `cursor` for the next page. Null on the last page.
    #[serde(rename = "nextCursor")]
    pub next_cursor: Option<String>,
}

open_enum! {
    /// Where a job is. New values can appear: treat an unknown one as running and read the job again later.
    ///
    /// - `ASSIGNING`: looking for a courier. Only on a `job_request`. Next: `PACKAGE_ASSIGNED`. Do: accept or decline
    /// - `PACKAGE_ASSIGNED`: your rider has it, nothing collected yet. Next: `PACKAGE_COLLECTED` or `CANCELLED`. Do: go to the pickup. The only state in which `assign_job` works
    /// - `PACKAGE_COLLECTED`: the rider has the goods. Next: `IN_TRANSIT` or a final state. Do: go to the next stop
    /// - `IN_TRANSIT`: on the way to, at, or between drop-offs. Next: a final state. Do: run the stop in `nextStopId`
    /// - `DELIVERED`: final. Everything was delivered
    /// - `PARTIALLY_DELIVERED`: final. Some drop-offs were delivered, others were not
    /// - `RETURNED`: final. Nothing was delivered and everything went back to the sender
    /// - `CANCELLED`: final. The job was cancelled. Do: tell the rider to stop
    JobStatus {
        /// looking for a courier. Only on a `job_request`. Next: `PACKAGE_ASSIGNED`. Do: accept or decline
        Assigning = "ASSIGNING",
        /// your rider has it, nothing collected yet. Next: `PACKAGE_COLLECTED` or `CANCELLED`. Do: go to the pickup. The only state in which `assign_job` works
        PackageAssigned = "PACKAGE_ASSIGNED",
        /// the rider has the goods. Next: `IN_TRANSIT` or a final state. Do: go to the next stop
        PackageCollected = "PACKAGE_COLLECTED",
        /// on the way to, at, or between drop-offs. Next: a final state. Do: run the stop in `nextStopId`
        InTransit = "IN_TRANSIT",
        /// final. Everything was delivered
        Delivered = "DELIVERED",
        /// final. Some drop-offs were delivered, others were not
        PartiallyDelivered = "PARTIALLY_DELIVERED",
        /// final. Nothing was delivered and everything went back to the sender
        Returned = "RETURNED",
        /// final. The job was cancelled. Do: tell the rider to stop
        Cancelled = "CANCELLED",
    }
}

open_enum! {
    /// A call you can make now.
    ///
    /// - `ACCEPT`: `accept_job`
    /// - `DECLINE`: `decline_job`
    /// - `ASSIGN`: `assign_job`
    JobAction {
        /// `accept_job`
        Accept = "ACCEPT",
        /// `decline_job`
        Decline = "DECLINE",
        /// `assign_job`
        Assign = "ASSIGN",
    }
}

/// One of your riders who can take this request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobOffer {
    /// Send it to `accept_job` or `decline_job`.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// Their name, so your dispatcher can choose. Null when unknown.
    #[serde(rename = "riderName")]
    pub rider_name: Option<String>,
    /// Answer before this. It can move later; the offer ends sooner only if the job is taken or cancelled.
    #[serde(rename = "expiresAt")]
    pub expires_at: String,
    /// About how far the rider is from the pickup, in a straight line, in whole kilometres. Null when unknown.
    #[serde(rename = "distanceToPickupKm")]
    pub distance_to_pickup_km: Option<i64>,
    /// True: they are on a job now, and this one would follow it.
    #[serde(rename = "nextJob")]
    pub next_job: bool,
}

/// An exact amount. Read it with a decimal or big-integer type, never a float. `150000` in NGN is 1,500.00 naira.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MoneyWire {
    /// Whole minor units (kobo, cents), as a string.
    #[serde(rename = "amountMinor")]
    pub amount_minor: String,
    /// ISO 4217 code. It decides how many minor units make one: 100 for NGN and USD, 1 for JPY.
    pub currency: String,
}

/// An accepted request that the customer still has to pay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WaitingForPayment {
    /// Your rider who accepted.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// The customer has until then. It can move a little later.
    #[serde(rename = "payBy")]
    pub pay_by: String,
}

open_enum! {
    /// `PRIORITY`: as fast as possible. `STANDARD`: now. `SCHEDULED`: in the window below.
    Urgency {
        /// `PRIORITY`.
        Priority = "PRIORITY",
        /// `STANDARD`.
        Standard = "STANDARD",
        /// `SCHEDULED`.
        Scheduled = "SCHEDULED",
    }
}

/// When to collect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PickupTiming {
    /// `PRIORITY`: as fast as possible. `STANDARD`: now. `SCHEDULED`: in the window below.
    pub urgency: Urgency,
    /// Start of the window. Null unless `SCHEDULED`.
    pub from: Option<String>,
    /// End of the window. Null unless `SCHEDULED`.
    pub to: Option<String>,
    /// Time zone of the pickup, for showing the window. Null unless `SCHEDULED`.
    #[serde(rename = "timeZone")]
    pub time_zone: Option<String>,
}

/// All packages together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TotalWeight {
    /// Kilograms, as a decimal string.
    pub kg: String,
    /// How many pieces.
    pub quantity: i64,
}

open_enum! {
    /// The values of `Goods.handling[]`.
    Handling {
        /// `FRAGILE`.
        Fragile = "FRAGILE",
        /// `KEEP_UPRIGHT`.
        KeepUpright = "KEEP_UPRIGHT",
        /// `NO_STACKING`.
        NoStacking = "NO_STACKING",
        /// `KEEP_DRY`.
        KeepDry = "KEEP_DRY",
        /// `KEEP_FLAT`.
        KeepFlat = "KEEP_FLAT",
        /// `PERISHABLE`.
        Perishable = "PERISHABLE",
        /// `TEMPERATURE_CONTROLLED`.
        TemperatureControlled = "TEMPERATURE_CONTROLLED",
        /// `LIQUID`.
        Liquid = "LIQUID",
    }
}

/// What is carried, without anything the sender typed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Goods {
    /// Null when unknown.
    #[serde(rename = "totalWeight")]
    pub total_weight: Option<TotalWeight>,
    /// Names of the package types.
    #[serde(rename = "packageTypes")]
    pub package_types: Vec<String>,
    /// How to handle them. Empty: nothing special.
    pub handling: Vec<Handling>,
    /// For goods that spoil: deliver within this time after pickup. Null: no limit.
    #[serde(rename = "deliverWithinMinutes")]
    pub deliver_within_minutes: Option<i64>,
    /// Worth a lot. The value itself is never shown.
    #[serde(rename = "highValue")]
    pub high_value: bool,
    /// The rider must check the receiver's ID.
    #[serde(rename = "checkRecipientId")]
    pub check_recipient_id: bool,
}

open_enum! {
    /// What happens at a stop.
    ///
    /// - `PICKUP`: the rider collects packages
    /// - `DROPOFF`: the rider delivers packages
    /// - `RETURN`: packages go back to the sender. Added when a drop-off fails
    /// - `HANDOVER`: packages change rider at a sorting centre. Only in the app
    StopKind {
        /// the rider collects packages
        Pickup = "PICKUP",
        /// the rider delivers packages
        Dropoff = "DROPOFF",
        /// packages go back to the sender. Added when a drop-off fails
        Return = "RETURN",
        /// packages change rider at a sorting centre. Only in the app
        Handover = "HANDOVER",
    }
}

/// Roughly where a stop is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Area {
    /// City or local area. Null when unknown.
    pub city: Option<String>,
    /// State or region. Null when unknown.
    pub state: Option<String>,
    /// ISO 3166 two letters.
    #[serde(rename = "countryCode")]
    pub country_code: String,
}

/// One stop of a request. Area only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobRequestStop {
    /// The stop. It keeps this id after you accept.
    pub id: String,
    /// What happens there.
    pub kind: StopKind,
    /// Its place in the route, from 1.
    pub position: Option<i64>,
    /// Roughly where.
    pub area: Area,
    /// Do not come before this. Null: any time.
    #[serde(rename = "windowStart")]
    pub window_start: Option<String>,
    /// Do not come after this. Null: any time.
    #[serde(rename = "windowEnd")]
    pub window_end: Option<String>,
}

/// Send this as `location` to be at the stop in `nextStopId`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PracticePoint {
    /// Latitude.
    pub lat: f64,
    /// Longitude.
    pub lon: f64,
}

/// What a real person would know. Only on practice jobs.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PracticeHelp {
    /// The receiver's code: send it to `complete_stop`.
    #[serde(rename = "dropoffCode")]
    pub dropoff_code: String,
    /// Send this one to see `CODE_INVALID`, and five times to see `CODE_LOCKED`.
    #[serde(rename = "wrongCode")]
    pub wrong_code: String,
    /// Send this as `location` to be at the stop in `nextStopId`.
    #[serde(rename = "standHere")]
    pub stand_here: PracticePoint,
    /// Send this one to see `TOO_FAR_FROM_STOP`.
    #[serde(rename = "standTooFar")]
    pub stand_too_far: PracticePoint,
}

impl std::fmt::Debug for PracticeHelp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PracticeHelp")
            .field("dropoff_code", &super::Hidden)
            .field("wrong_code", &self.wrong_code)
            .field("stand_here", &self.stand_here)
            .field("stand_too_far", &self.stand_too_far)
            .finish()
    }
}

/// A job your riders can take. Nothing about the customer is in it: accept first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobRequest {
    /// Always `job_request`.
    pub object: String,
    /// The job. It keeps this id after you accept.
    pub id: String,
    /// True: a real job. False: a practice job.
    pub livemode: bool,
    /// Always `ASSIGNING`.
    pub status: JobStatus,
    /// What you can do now.
    pub actions: Vec<JobAction>,
    /// Your riders who can take it, first deadline first. At least one.
    pub offers: Vec<JobOffer>,
    /// What your company gets, after Waysdrop's commission.
    pub pay: MoneyWire,
    /// True: accepting agrees the price, and the job is yours only once the customer has paid.
    #[serde(rename = "customerPaysAfterAccept")]
    pub customer_pays_after_accept: bool,
    /// A rider of yours accepted and the customer has not paid yet. Null: nobody of yours is waiting.
    #[serde(rename = "waitingForPayment")]
    pub waiting_for_payment: Option<WaitingForPayment>,
    /// True: a receiver pays for the goods on their own phone before you hand them over.
    #[serde(rename = "payOnDelivery")]
    pub pay_on_delivery: bool,
    /// True: a buyer sends an order back to a store.
    #[serde(rename = "isReturn")]
    pub is_return: bool,
    /// When to collect.
    pub timing: PickupTiming,
    /// The vehicle the customer asked for. Null: any.
    #[serde(rename = "vehicleType")]
    pub vehicle_type: Option<String>,
    /// What is carried.
    pub goods: Goods,
    /// The route, in visiting order.
    pub stops: Vec<JobRequestStop>,
    /// Length of the whole route, in whole kilometres. Null when unknown.
    #[serde(rename = "distanceKm")]
    pub distance_km: Option<i64>,
    /// When it was booked.
    #[serde(rename = "createdAt")]
    pub created_at: String,
    /// Only on practice jobs. Live jobs do not have this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub practice: Option<PracticeHelp>,
}

open_enum! {
    /// Null: run it here or in the app. `SORTING_ROUTE`: it goes through a sorting centre, so run it in the app; stop calls answer 409 `ON_SORTING_ROUTE`.
    AppOnly {
        /// `SORTING_ROUTE`.
        SortingRoute = "SORTING_ROUTE",
    }
}

open_enum! {
    /// `VISIBLE`: `customer` and package names are filled in. `NOT_INCLUDED`: this is a list; call `get_job` for them. `HIDDEN`: the job is over, so nobody gets them any more.
    CustomerDetails {
        /// `VISIBLE`.
        Visible = "VISIBLE",
        /// `NOT_INCLUDED`.
        NotIncluded = "NOT_INCLUDED",
        /// `HIDDEN`.
        Hidden = "HIDDEN",
    }
}

open_enum! {
    /// Where a stop is.
    ///
    /// - `PENDING`: not started; an earlier stop comes first. Next: `EN_ROUTE`, `SKIPPED` or `CANCELLED`. Do: wait
    /// - `EN_ROUTE`: the rider is on the way. Set by Waysdrop when the job is accepted or the stop before it ends. Next: `ARRIVED`, `COMPLETED`, `FAILED`, `SKIPPED` or `CANCELLED`. Do: call `arrive_at_stop` when there
    /// - `ARRIVED`: the rider is there. Next: `COMPLETED` or `FAILED`. Do: finish it
    /// - `COMPLETED`: final. Done
    /// - `FAILED`: final. It could not be done; `failedReason` says why
    /// - `SKIPPED`: final. Not visited, because its packages were never collected
    /// - `CANCELLED`: final. Removed with the job or by the sender
    StopStatus {
        /// not started; an earlier stop comes first. Next: `EN_ROUTE`, `SKIPPED` or `CANCELLED`. Do: wait
        Pending = "PENDING",
        /// the rider is on the way. Set by Waysdrop when the job is accepted or the stop before it ends. Next: `ARRIVED`, `COMPLETED`, `FAILED`, `SKIPPED` or `CANCELLED`. Do: call `arrive_at_stop` when there
        EnRoute = "EN_ROUTE",
        /// the rider is there. Next: `COMPLETED` or `FAILED`. Do: finish it
        Arrived = "ARRIVED",
        /// final. Done
        Completed = "COMPLETED",
        /// final. It could not be done; `failedReason` says why
        Failed = "FAILED",
        /// final. Not visited, because its packages were never collected
        Skipped = "SKIPPED",
        /// final. Removed with the job or by the sender
        Cancelled = "CANCELLED",
    }
}

open_enum! {
    /// A call you can make now for this stop, for the rider who has the job. An empty list means nothing to do here yet, or ever.
    ///
    /// - `START`: `start_stop`
    /// - `ARRIVE`: `arrive_at_stop`
    /// - `GET_PICKUP_CODE`: `get_pickup_code`
    /// - `COMPLETE`: `complete_stop`
    /// - `FAIL`: `fail_stop`
    StopAction {
        /// `start_stop`
        Start = "START",
        /// `arrive_at_stop`
        Arrive = "ARRIVE",
        /// `get_pickup_code`
        GetPickupCode = "GET_PICKUP_CODE",
        /// `complete_stop`
        Complete = "COMPLETE",
        /// `fail_stop`
        Fail = "FAIL",
    }
}

/// The exact place and who to ask for. Personal data: show it to the rider and delete it when the job is over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct StopCustomer {
    /// Street address.
    #[serde(rename = "addressLine1")]
    pub address_line1: String,
    /// Floor or unit. Null when not given.
    pub floor: Option<String>,
    /// Something near it. Null when not given.
    pub landmark: Option<String>,
    /// Latitude of the pin. Null when there is no good pin: use the address.
    pub lat: Option<f64>,
    /// Longitude of the pin. Null together with `lat`.
    pub lon: Option<f64>,
    /// Who to ask for. Null when not given.
    #[serde(rename = "contactName")]
    pub contact_name: Option<String>,
    /// Their phone, with country code. Null when not given.
    #[serde(rename = "contactPhone")]
    pub contact_phone: Option<String>,
    /// Their note for the rider. Null when not given.
    pub instructions: Option<String>,
}

/// A package at a stop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct StopPackage {
    /// The package. The same id at its pickup and its drop-off.
    pub id: String,
    /// What the sender called it. Null unless `customerDetails` is `VISIBLE`.
    pub name: Option<String>,
    /// More about it. Null when not given, or unless `customerDetails` is `VISIBLE`.
    pub description: Option<String>,
    /// How many pieces.
    pub quantity: i64,
    /// Its type.
    #[serde(rename = "packageType")]
    pub package_type: String,
}

open_enum! {
    /// Where the payment of a pay-on-delivery drop-off is.
    ///
    /// - `NOT_OPEN`: the goods are not collected yet
    /// - `AWAITING_PAYMENT`: the receiver can pay now
    /// - `PAID`: paid. The stop can be completed
    /// - `LOCKED`: Waysdrop support is looking at it
    /// - `CLOSED`: ended unpaid
    /// - `REFUNDED`: paid back
    CollectStatus {
        /// the goods are not collected yet
        NotOpen = "NOT_OPEN",
        /// the receiver can pay now
        AwaitingPayment = "AWAITING_PAYMENT",
        /// paid. The stop can be completed
        Paid = "PAID",
        /// Waysdrop support is looking at it
        Locked = "LOCKED",
        /// ended unpaid
        Closed = "CLOSED",
        /// paid back
        Refunded = "REFUNDED",
    }
}

/// Pay on delivery at this drop-off. The receiver pays Waysdrop on their own phone. The rider never takes money.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Collect {
    /// What the receiver pays.
    pub amount: MoneyWire,
    /// Complete the stop only when `PAID`.
    pub status: CollectStatus,
}

open_enum! {
    /// Why a stop could not be done.
    ///
    /// - `RECIPIENT_UNREACHABLE`: nobody answers at the stop
    /// - `ADDRESS_NOT_FOUND`: the place cannot be found
    /// - `RECIPIENT_REFUSED`: they refuse to hand over or take the goods
    /// - `ACCESS_DENIED`: the rider cannot get in
    /// - `UNSAFE`: the place is not safe
    /// - `OTHER`: something else; add a `note`
    StopFailReason {
        /// nobody answers at the stop
        RecipientUnreachable = "RECIPIENT_UNREACHABLE",
        /// the place cannot be found
        AddressNotFound = "ADDRESS_NOT_FOUND",
        /// they refuse to hand over or take the goods
        RecipientRefused = "RECIPIENT_REFUSED",
        /// the rider cannot get in
        AccessDenied = "ACCESS_DENIED",
        /// the place is not safe
        Unsafe = "UNSAFE",
        /// something else; add a `note`
        Other = "OTHER",
    }
}

open_enum! {
    /// Where the check of the trip pay is.
    ///
    /// - `UNDER_REVIEW`: staff are checking it; nothing is paid yet. Next: `APPROVED` or `REJECTED`. Do: nothing, wait for `job.changed`
    /// - `APPROVED`: final. It is paid to your company: at once, or, for a drop-off approved while the job still runs, with the job's `pay`
    /// - `REJECTED`: final. It is not paid. Contact support if you have a question
    TripPayReviewStatus {
        /// staff are checking it; nothing is paid yet. Next: `APPROVED` or `REJECTED`. Do: nothing, wait for `job.changed`
        UnderReview = "UNDER_REVIEW",
        /// final. It is paid to your company: at once, or, for a drop-off approved while the job still runs, with the job's `pay`
        Approved = "APPROVED",
        /// final. It is not paid. Contact support if you have a question
        Rejected = "REJECTED",
    }
}

/// The check of the pay for a failed pickup or drop-off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TripPayReview {
    /// Where the check is.
    pub status: TripPayReviewStatus,
    /// What your company gets if it is approved, after commission.
    pub amount: MoneyWire,
}

/// One stop of a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobStop {
    /// The stop. Use it in the stop calls.
    pub id: String,
    /// What happens there.
    pub kind: StopKind,
    /// Where it is now.
    pub status: StopStatus,
    /// Its place in the route, from 1. Null when it is skipped or cancelled.
    pub position: Option<i64>,
    /// What you can do now. Empty: nothing.
    pub actions: Vec<StopAction>,
    /// True: a code finishes this stop. At a `PICKUP` the rider shows it (`get_pickup_code`). At a `DROPOFF` or `RETURN` the receiver reads theirs out and you send it (`complete_stop`).
    #[serde(rename = "codeRequired")]
    pub code_required: bool,
    /// Roughly where.
    pub area: Area,
    /// The exact place and contact. Null unless `customerDetails` is `VISIBLE`.
    pub customer: Option<StopCustomer>,
    /// What to collect or hand over here.
    pub packages: Vec<StopPackage>,
    /// Pay on delivery here. Null: nothing to collect.
    pub collect: Option<Collect>,
    /// Do not come before this. Null: any time.
    #[serde(rename = "windowStart")]
    pub window_start: Option<String>,
    /// Do not come after this. Null: any time.
    #[serde(rename = "windowEnd")]
    pub window_end: Option<String>,
    /// When the rider arrived. Null until then.
    #[serde(rename = "arrivedAt")]
    pub arrived_at: Option<String>,
    /// When it was finished. Null until then.
    #[serde(rename = "completedAt")]
    pub completed_at: Option<String>,
    /// Why it failed. Null unless it failed, or while `graceEndsAt` runs.
    #[serde(rename = "failedReason")]
    pub failed_reason: Option<StopFailReason>,
    /// What the trip to this failed stop earns, after commission. For a drop-off it is the way there and the way back, and it is set only if staff checked it: else that pay is just part of the job's `pay`. Null when it earns nothing, while staff check it, and when they reject it.
    #[serde(rename = "tripPay")]
    pub trip_pay: Option<MoneyWire>,
    /// Set when Waysdrop staff check that pay first. It stays here after the job is over. Until they approve, the job's `pay` leaves it out. Null: no check.
    #[serde(rename = "tripPayReview")]
    pub trip_pay_review: Option<TripPayReview>,
    /// A failure was reported, and counts from this time. Until then the stop can still be completed. Null: none reported.
    #[serde(rename = "graceEndsAt")]
    pub grace_ends_at: Option<String>,
}

/// A job of your company. The same shape in the list and in `get_job`; only `get_job` fills in the customer's details.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Job {
    /// Always `job`.
    pub object: String,
    /// The job.
    pub id: String,
    /// True: a real job. False: a practice job.
    pub livemode: bool,
    /// Where it is now.
    pub status: JobStatus,
    /// The rider who has it. Send this id in every stop call. Null while the job rests at a sorting centre, between two riders.
    #[serde(rename = "riderId")]
    pub rider_id: Option<String>,
    /// What you can do with the job now. `ASSIGN` only before collection.
    pub actions: Vec<JobAction>,
    /// The stop to work on now. Null when the job is over.
    #[serde(rename = "nextStopId")]
    pub next_stop_id: Option<String>,
    /// Null: run it here or in the app. `SORTING_ROUTE`: it goes through a sorting centre, so run it in the app; stop calls answer 409 `ON_SORTING_ROUTE`.
    #[serde(rename = "appOnly")]
    pub app_only: Option<AppOnly>,
    /// `VISIBLE`: `customer` and package names are filled in. `NOT_INCLUDED`: this is a list; call `get_job` for them. `HIDDEN`: the job is over, so nobody gets them any more.
    #[serde(rename = "customerDetails")]
    pub customer_details: CustomerDetails,
    /// What your company gets, after Waysdrop's commission. It can change when stops change. On a `CANCELLED` job it is the pay that was agreed, not money you got: the stop's `tripPay` says what a trip to a failed stop earned.
    pub pay: MoneyWire,
    /// True: a buyer sends an order back to a store.
    #[serde(rename = "isReturn")]
    pub is_return: bool,
    /// When to collect.
    pub timing: PickupTiming,
    /// What is carried. Null when the job is over.
    pub goods: Option<Goods>,
    /// The route, in visiting order. Stops that are skipped or cancelled come last.
    pub stops: Vec<JobStop>,
    /// When it was booked.
    #[serde(rename = "createdAt")]
    pub created_at: String,
    /// The last change to the job or a stop.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    /// Only on practice jobs. Live jobs do not have this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub practice: Option<PracticeHelp>,
}

closed_enum! {
    /// The values of `listJobs.state`.
    JobState {
        /// `ACTIVE`.
        Active = "ACTIVE",
        /// `PAST`.
        Past = "PAST",
    }
}

/// Who takes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct AcceptJobRequest {
    /// A rider from the request's `offers`.
    #[serde(rename = "riderId")]
    pub rider_id: String,
}

impl AcceptJobRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(rider_id: impl Into<String>) -> Self {
        Self {
            rider_id: rider_id.into(),
        }
    }
}

open_enum! {
    /// `ASSIGNED`: the job is yours. `PENDING_PAYMENT`: the price is agreed and the customer pays now. Wait for `job.assigned` (paid, it is yours). If they miss `payBy`, you get `job.changed` with `PAYMENT_MISSED` and the request opens again. The rider who accepted can't accept this job again, not even at a higher price. Another rider of yours can, while `get_job` lists them in `offers`. If it answers `JOB_NOT_FOUND`, none of your riders can. `job.request_closed` means it is gone.
    AcceptStatus {
        /// `ASSIGNED`.
        Assigned = "ASSIGNED",
        /// `PENDING_PAYMENT`.
        PendingPayment = "PENDING_PAYMENT",
    }
}

/// Where a stop is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct StopProgress {
    /// The stop.
    pub id: String,
    /// What happens there.
    pub kind: StopKind,
    /// Where it is now.
    pub status: StopStatus,
    /// What you can do now. Empty: nothing.
    pub actions: Vec<StopAction>,
}

/// The answer of every write on a job: ids, states and what you can do next. Never customer details; call `get_job` for those.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobProgress {
    /// The job.
    #[serde(rename = "jobId")]
    pub job_id: String,
    /// Where the job is now.
    pub status: JobStatus,
    /// The rider who has it. Null while it is a request, or while the job rests at a sorting centre, between two riders.
    #[serde(rename = "riderId")]
    pub rider_id: Option<String>,
    /// What you can do with the job now.
    pub actions: Vec<JobAction>,
    /// The stop to work on now. Null when the job is over, or not yours yet.
    #[serde(rename = "nextStopId")]
    pub next_stop_id: Option<String>,
    /// The route, in visiting order.
    pub stops: Vec<StopProgress>,
}

/// What accepting did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AcceptJobResult {
    /// `ASSIGNED`: the job is yours. `PENDING_PAYMENT`: the price is agreed and the customer pays now. Wait for `job.assigned` (paid, it is yours). If they miss `payBy`, you get `job.changed` with `PAYMENT_MISSED` and the request opens again. The rider who accepted can't accept this job again, not even at a higher price. Another rider of yours can, while `get_job` lists them in `offers`. If it answers `JOB_NOT_FOUND`, none of your riders can. `job.request_closed` means it is gone.
    pub status: AcceptStatus,
    /// With `PENDING_PAYMENT`: the customer has until then. Else null.
    #[serde(rename = "payBy")]
    pub pay_by: Option<String>,
    /// The job. Null with `PENDING_PAYMENT`. Call `get_job` for the address and contacts.
    pub job: Option<JobProgress>,
}

closed_enum! {
    /// Why your riders decline.
    ///
    /// - `PRICE_TOO_LOW`: the pay is too low
    /// - `TOO_FAR`: the pickup or route is too far
    /// - `NOT_AVAILABLE`: not free now
    /// - `CANT_CARRY`: the goods do not suit the vehicle
    /// - `OTHER`: something else; add a `note`
    DeclineReason {
        /// the pay is too low
        PriceTooLow = "PRICE_TOO_LOW",
        /// the pickup or route is too far
        TooFar = "TOO_FAR",
        /// not free now
        NotAvailable = "NOT_AVAILABLE",
        /// the goods do not suit the vehicle
        CantCarry = "CANT_CARRY",
        /// something else; add a `note`
        Other = "OTHER",
    }
}

/// Who declines, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct DeclineJobRequest {
    /// Riders from the request's `offers`. Name all of them to refuse for the company.
    #[serde(rename = "riderIds")]
    pub rider_ids: Vec<String>,
    /// Why. Optional.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<DeclineReason>,
    /// More about it, for Waysdrop staff. Optional.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl DeclineJobRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(rider_ids: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            rider_ids: rider_ids.into_iter().map(Into::into).collect(),
            reason: None,
            note: None,
        }
    }

    /// Sets `reason`.
    pub fn reason(mut self, reason: DeclineReason) -> Self {
        self.reason = Some(reason);
        self
    }

    /// Sets `note`.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// What declining did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DeclineJobResult {
    /// Riders whose offer has ended.
    #[serde(rename = "declinedRiderIds")]
    pub declined_rider_ids: Vec<String>,
    /// Your riders who can still take it. Empty: the request is closed for you.
    #[serde(rename = "remainingRiderIds")]
    pub remaining_rider_ids: Vec<String>,
}

/// From whom to whom.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct AssignJobRequest {
    /// The rider who gets the job.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// The rider who has it now (the job's `riderId`). If that changed, nothing moves and you get 409 `JOB_RIDER_CHANGED`.
    #[serde(rename = "expectedRiderId")]
    pub expected_rider_id: String,
}

impl AssignJobRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(rider_id: impl Into<String>, expected_rider_id: impl Into<String>) -> Self {
        Self {
            rider_id: rider_id.into(),
            expected_rider_id: expected_rider_id.into(),
        }
    }
}

/// Who is on the way.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct StartStopRequest {
    /// The rider this is about. Required: we never guess it from the key.
    #[serde(rename = "riderId")]
    pub rider_id: String,
}

impl StartStopRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(rider_id: impl Into<String>) -> Self {
        Self {
            rider_id: rider_id.into(),
        }
    }
}

/// What the action did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct StopActionResult {
    /// The stop you acted on.
    #[serde(rename = "stopId")]
    pub stop_id: String,
    /// The job as it is now. Go on with `nextStopId`.
    pub job: JobProgress,
    /// Returns to the sender that a failed drop-off added. Else empty.
    #[serde(rename = "returnStopIds")]
    pub return_stop_ids: Vec<String>,
    /// Drop-offs a failed pickup made pointless. Else empty.
    #[serde(rename = "skippedStopIds")]
    pub skipped_stop_ids: Vec<String>,
    /// What the trip to a failed stop earns, after commission. For a drop-off, set only if staff checked it. Null when it earns nothing, while staff check it, and when they reject it.
    #[serde(rename = "tripPay")]
    pub trip_pay: Option<MoneyWire>,
    /// Set when Waysdrop staff check the trip pay of a failed pickup or drop-off before paying it. A drop-off is checked when only your server said the rider was there. Null: no check.
    #[serde(rename = "tripPayReview")]
    pub trip_pay_review: Option<TripPayReview>,
}

/// Where the rider is, as their phone measured it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct RiderLocation {
    /// Latitude.
    pub lat: f64,
    /// Longitude.
    pub lon: f64,
    /// How exact it is, in metres, as the phone says. Left out: unknown, and no accuracy is counted in your favour.
    #[serde(rename = "accuracyM", skip_serializing_if = "Option::is_none")]
    pub accuracy_m: Option<f64>,
    /// When the phone measured it. At most 2 minutes ago in a stop call, 60 seconds in `send_rider_locations`, and never in the future. Left out: now.
    #[serde(rename = "capturedAt", skip_serializing_if = "Option::is_none")]
    pub captured_at: Option<String>,
    /// True when the phone says the position is simulated. Always pass it on when you know it. Left out: false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mocked: Option<bool>,
}

impl RiderLocation {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(lat: f64, lon: f64) -> Self {
        Self {
            lat,
            lon,
            accuracy_m: None,
            captured_at: None,
            mocked: None,
        }
    }

    /// Sets `accuracyM`.
    pub fn accuracy_m(mut self, accuracy_m: f64) -> Self {
        self.accuracy_m = Some(accuracy_m);
        self
    }

    /// Sets `capturedAt`.
    pub fn captured_at(mut self, captured_at: impl Into<String>) -> Self {
        self.captured_at = Some(captured_at.into());
        self
    }

    /// Sets `mocked`.
    pub fn mocked(mut self, mocked: bool) -> Self {
        self.mocked = Some(mocked);
        self
    }
}

/// Who arrived, and where they are.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct ArriveAtStopRequest {
    /// The rider this is about. Required: we never guess it from the key.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// Where they are now.
    pub location: RiderLocation,
}

impl ArriveAtStopRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(rider_id: impl Into<String>, location: RiderLocation) -> Self {
        Self {
            rider_id: rider_id.into(),
            location,
        }
    }
}

open_enum! {
    /// Who confirms: the `STORE`, the `SENDER` in their app, or the `CONTACT` at the pickup, through a link we send them.
    ConfirmBy {
        /// `STORE`.
        Store = "STORE",
        /// `SENDER`.
        Sender = "SENDER",
        /// `CONTACT`.
        Contact = "CONTACT",
    }
}

/// What the rider shows at a pickup. Secret.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PickupCode {
    /// The pickup.
    #[serde(rename = "stopId")]
    pub stop_id: String,
    /// Only this rider may show it.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// 4 digits. Keep it as text.
    pub code: String,
    /// Draw exactly this text as a QR code, unchanged: the same one the Waysdrop app shows. Works once. About 230 characters, so use the low error correction level (L), dark on a white background, and no logo.
    #[serde(rename = "qrText")]
    pub qr_text: String,
    /// The QR stops working then, about 45 seconds after you asked. Ask again for a new one, about every 30 seconds while it is on screen. The digits stay the same.
    #[serde(rename = "expiresAt")]
    pub expires_at: String,
    /// Who confirms: the `STORE`, the `SENDER` in their app, or the `CONTACT` at the pickup, through a link we send them.
    #[serde(rename = "confirmBy")]
    pub confirm_by: ConfirmBy,
    /// True: the contact has their link.
    #[serde(rename = "linkSent")]
    pub link_sent: bool,
}

impl std::fmt::Debug for PickupCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PickupCode")
            .field("stop_id", &self.stop_id)
            .field("rider_id", &self.rider_id)
            .field("code", &super::Hidden)
            .field("qr_text", &super::Hidden)
            .field("expires_at", &self.expires_at)
            .field("confirm_by", &self.confirm_by)
            .field("link_sent", &self.link_sent)
            .finish()
    }
}

open_enum! {
    /// What the image is.
    ProofKind {
        /// `PHOTO`.
        Photo = "PHOTO",
        /// `SIGNATURE`.
        Signature = "SIGNATURE",
    }
}

/// One image for one stop.
#[derive(Debug)]
#[non_exhaustive]
pub struct UploadProofRequest {
    /// The rider this is about. Required: we never guess it from the key.
    pub rider_id: String,
    /// The stop it proves.
    pub stop_id: String,
    /// What the image is.
    pub kind: ProofKind,
    /// The image: JPG, PNG, WebP or AVIF, up to 9 MB.
    pub file: CourierFile,
}

impl UploadProofRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(rider_id: impl Into<String>, stop_id: impl Into<String>, kind: ProofKind, file: CourierFile) -> Self {
        Self {
            rider_id: rider_id.into(),
            stop_id: stop_id.into(),
            kind,
            file,
        }
    }
}

/// A stored image, not used yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Proof {
    /// Send it in `proofIds`.
    pub id: String,
    /// What it is.
    pub kind: ProofKind,
    /// The only stop it works for.
    #[serde(rename = "stopId")]
    pub stop_id: String,
    /// The only rider it works for.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// It is deleted then if you have not used it.
    #[serde(rename = "expiresAt")]
    pub expires_at: String,
}

closed_enum! {
    /// Why nobody could confirm the rider's pickup code.
    ///
    /// - `NO_PHONE_OR_INTERNET`: the sender has no phone or internet
    /// - `LINK_NOT_RECEIVED`: their link did not arrive
    /// - `CODE_NOT_ACCEPTED`: the code was refused
    /// - `NOBODY_ABLE_TO_CONFIRM`: nobody there may confirm
    /// - `OTHER`: something else; `note` is then required
    PhotoFallbackReason {
        /// the sender has no phone or internet
        NoPhoneOrInternet = "NO_PHONE_OR_INTERNET",
        /// their link did not arrive
        LinkNotReceived = "LINK_NOT_RECEIVED",
        /// the code was refused
        CodeNotAccepted = "CODE_NOT_ACCEPTED",
        /// nobody there may confirm
        NobodyAbleToConfirm = "NOBODY_ABLE_TO_CONFIRM",
        /// something else; `note` is then required
        Other = "OTHER",
    }
}

/// Only for a pickup nobody can confirm.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct PhotoFallback {
    /// Why.
    pub reason: PhotoFallbackReason,
    /// More about it. Required with `OTHER`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl PhotoFallback {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(reason: PhotoFallbackReason) -> Self {
        Self {
            reason,
            note: None,
        }
    }

    /// Sets `note`.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// How the stop was finished.
#[derive(Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct CompleteStopRequest {
    /// The rider this is about. Required: we never guess it from the key.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// Where the rider is now.
    pub location: RiderLocation,
    /// The receiver's 4 digits. Required at a drop-off or return with `codeRequired: true`. Do not send it at a pickup. Keep it as text: `0482` is a real code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Up to one photo and one signature from `upload_proof`. Optional, except with `photoFallback` (one photo).
    #[serde(rename = "proofIds", skip_serializing_if = "Option::is_none")]
    pub proof_ids: Option<Vec<String>>,
    /// Who took it. Optional. Drop-offs and returns only.
    #[serde(rename = "receiverName", skip_serializing_if = "Option::is_none")]
    pub receiver_name: Option<String>,
    /// Only at a pickup, when nobody can confirm the code.
    #[serde(rename = "photoFallback", skip_serializing_if = "Option::is_none")]
    pub photo_fallback: Option<PhotoFallback>,
}

impl std::fmt::Debug for CompleteStopRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompleteStopRequest")
            .field("rider_id", &self.rider_id)
            .field("location", &self.location)
            .field("code", &self.code.as_ref().map(|_| super::Hidden))
            .field("proof_ids", &self.proof_ids)
            .field("receiver_name", &self.receiver_name)
            .field("photo_fallback", &self.photo_fallback)
            .finish()
    }
}

impl CompleteStopRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(rider_id: impl Into<String>, location: RiderLocation) -> Self {
        Self {
            rider_id: rider_id.into(),
            location,
            code: None,
            proof_ids: None,
            receiver_name: None,
            photo_fallback: None,
        }
    }

    /// Sets `code`.
    pub fn code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// Sets `proofIds`.
    pub fn proof_ids(mut self, proof_ids: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.proof_ids = Some(proof_ids.into_iter().map(Into::into).collect());
        self
    }

    /// Sets `receiverName`.
    pub fn receiver_name(mut self, receiver_name: impl Into<String>) -> Self {
        self.receiver_name = Some(receiver_name.into());
        self
    }

    /// Sets `photoFallback`.
    pub fn photo_fallback(mut self, photo_fallback: PhotoFallback) -> Self {
        self.photo_fallback = Some(photo_fallback);
        self
    }
}

/// Why the stop could not be done.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct FailStopRequest {
    /// The rider this is about. Required: we never guess it from the key.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// Where the rider is now.
    pub location: RiderLocation,
    /// What happened.
    pub reason: StopFailReason,
    /// More about it. Optional.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl FailStopRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(rider_id: impl Into<String>, location: RiderLocation, reason: StopFailReason) -> Self {
        Self {
            rider_id: rider_id.into(),
            location,
            reason,
            note: None,
        }
    }

    /// Sets `note`.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

closed_enum! {
    /// A kind of practice job.
    ///
    /// - `simple`: one pickup, one drop-off
    /// - `three_drops`: one pickup, three drop-offs
    /// - `pay_on_delivery`: the receiver pays before you hand over
    /// - `price_offer`: the customer pays only after you accept, so `accept_job` answers `PENDING_PAYMENT`
    /// - `return`: nobody can take the drop-off. Arrive and call `fail_stop`, then take the goods back
    PracticeScenario {
        /// one pickup, one drop-off
        Simple = "simple",
        /// one pickup, three drop-offs
        ThreeDrops = "three_drops",
        /// the receiver pays before you hand over
        PayOnDelivery = "pay_on_delivery",
        /// the customer pays only after you accept, so `accept_job` answers `PENDING_PAYMENT`
        PriceOffer = "price_offer",
        /// nobody can take the drop-off. Arrive and call `fail_stop`, then take the goods back
        Return = "return",
    }
}

/// Which kind.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct CreatePracticeJobRequest {
    /// What happens in it.
    pub scenario: PracticeScenario,
}

impl CreatePracticeJobRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(scenario: PracticeScenario) -> Self {
        Self {
            scenario,
        }
    }
}

closed_enum! {
    /// What the other side does.
    ///
    /// - `sender_confirms_pickup`: the sender confirms the rider's code, once the rider has arrived
    /// - `receiver_pays`: the receiver pays, in a `pay_on_delivery` job, once the goods are collected. No webhook: `collect.status` on the job turns `PAID`
    /// - `customer_pays`: the customer pays, in a `price_offer` job you accepted. The job is then yours, unless that rider has another running job by now
    /// - `customer_misses_payment`: the customer does not pay in time. The request opens again (`job.changed` with `PAYMENT_MISSED`), but the rider who accepted can't accept it again, as in a real job. The second time the job is cancelled (`job.request_closed`). When none of your other riders can take it, `job.request_closed` comes when the request ends: wait, or play `request_expires` or `another_courier_accepts`
    /// - `customer_changes_address`: a drop-off the rider has not arrived at yet moves, on a job you have
    /// - `customer_cancels`: the customer cancels. On a request you get `job.request_closed`; on your job `job.cancelled`, and only until the goods are collected
    /// - `another_courier_accepts`: someone else takes the request. Not while the customer is paying
    /// - `request_expires`: nobody answered in time. Not while the customer is paying
    PracticeEvent {
        /// the sender confirms the rider's code, once the rider has arrived
        SenderConfirmsPickup = "sender_confirms_pickup",
        /// the receiver pays, in a `pay_on_delivery` job, once the goods are collected. No webhook: `collect.status` on the job turns `PAID`
        ReceiverPays = "receiver_pays",
        /// the customer pays, in a `price_offer` job you accepted. The job is then yours, unless that rider has another running job by now
        CustomerPays = "customer_pays",
        /// the customer does not pay in time. The request opens again (`job.changed` with `PAYMENT_MISSED`), but the rider who accepted can't accept it again, as in a real job. The second time the job is cancelled (`job.request_closed`). When none of your other riders can take it, `job.request_closed` comes when the request ends: wait, or play `request_expires` or `another_courier_accepts`
        CustomerMissesPayment = "customer_misses_payment",
        /// a drop-off the rider has not arrived at yet moves, on a job you have
        CustomerChangesAddress = "customer_changes_address",
        /// the customer cancels. On a request you get `job.request_closed`; on your job `job.cancelled`, and only until the goods are collected
        CustomerCancels = "customer_cancels",
        /// someone else takes the request. Not while the customer is paying
        AnotherCourierAccepts = "another_courier_accepts",
        /// nobody answered in time. Not while the customer is paying
        RequestExpires = "request_expires",
    }
}

/// What should happen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct PlayPracticeEventRequest {
    /// Who does what.
    pub event: PracticeEvent,
}

impl PlayPracticeEventRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(event: PracticeEvent) -> Self {
        Self {
            event,
        }
    }
}

/// What your webhook address would have got.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PracticeEventList {
    /// The last 100 practice events, newest first. No pages.
    pub items: Vec<CourierEvent>,
}

open_enum! {
    /// Where a rider is with your company.
    ///
    /// - `PENDING`: invited, not answered. Next: `ACTIVE`, `DECLINED` or `EXPIRED`. Do: ask them to open the app
    /// - `ACTIVE`: on your team; can get jobs. Next: `DETACHED`
    /// - `DECLINED`: said no. Final. Do: invite again if you agree with them
    /// - `EXPIRED`: 7 days passed, or you withdrew it or invited them again. Final. Do: invite again
    /// - `DETACHED`: left or was removed. Final
    RiderStatus {
        /// invited, not answered. Next: `ACTIVE`, `DECLINED` or `EXPIRED`. Do: ask them to open the app
        Pending = "PENDING",
        /// on your team; can get jobs. Next: `DETACHED`
        Active = "ACTIVE",
        /// said no. Final. Do: invite again if you agree with them
        Declined = "DECLINED",
        /// 7 days passed, or you withdrew it or invited them again. Final. Do: invite again
        Expired = "EXPIRED",
        /// left or was removed. Final
        Detached = "DETACHED",
    }
}

open_enum! {
    /// `OWNER`: the company owner, who can ride too. `MEMBER`: everyone else.
    RiderRole {
        /// `OWNER`.
        Owner = "OWNER",
        /// `MEMBER`.
        Member = "MEMBER",
    }
}

/// A rider, or an invitation nobody accepted yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Rider {
    /// The rider. This is the `riderId` in every other call. Null until they accept the invitation.
    pub id: Option<String>,
    /// The invitation. It stays after they accept, so you can match the two. Null for the owner.
    #[serde(rename = "invitationId")]
    pub invitation_id: Option<String>,
    /// Where they are with your company.
    pub status: RiderStatus,
    /// `OWNER`: the company owner, who can ride too. `MEMBER`: everyone else.
    pub role: RiderRole,
    /// Their name on Waysdrop, or the one you invited. Null when you gave none.
    pub name: Option<String>,
    /// Job title in your company. Null for the owner.
    pub title: Option<String>,
    /// The vehicle they ride. Null: none, so they get no jobs.
    #[serde(rename = "vehicleId")]
    pub vehicle_id: Option<String>,
    /// Jobs they have now.
    #[serde(rename = "activeJobIds")]
    pub active_job_ids: Vec<String>,
    /// When we last got a position. Null: not in the last 24 hours, so they get no requests.
    #[serde(rename = "lastSeenAt")]
    pub last_seen_at: Option<String>,
    /// When the invitation ends. Null unless `PENDING`.
    #[serde(rename = "inviteExpiresAt")]
    pub invite_expires_at: Option<String>,
    /// When they were invited or joined.
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

closed_enum! {
    /// The values of `listRiders.status`.
    RiderStatusFilter {
        /// `PENDING`.
        Pending = "PENDING",
        /// `ACTIVE`.
        Active = "ACTIVE",
        /// `DECLINED`.
        Declined = "DECLINED",
        /// `EXPIRED`.
        Expired = "EXPIRED",
    }
}

/// Who to invite. At least a phone or an email.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct InviteRiderRequest {
    /// Their name, for your list.
    pub name: String,
    /// With country code. They must have verified this number on Waysdrop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    /// They must have verified this address on Waysdrop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// Job title. Left out: `Employee`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl InviteRiderRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            phone: None,
            email: None,
            title: None,
        }
    }

    /// Sets `phone`.
    pub fn phone(mut self, phone: impl Into<String>) -> Self {
        self.phone = Some(phone.into());
        self
    }

    /// Sets `email`.
    pub fn email(mut self, email: impl Into<String>) -> Self {
        self.email = Some(email.into());
        self
    }

    /// Sets `title`.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}

open_enum! {
    /// Whether we tell a rider about your invitation. It never tells whether the phone or email has a Waysdrop account.
    ///
    /// - `EMAIL`: we are emailing them
    /// - `NO_EMAIL`: no email this time, for example when they had one today. Do: tell them yourself
    /// - `PHONE_ONLY`: we do not text phone numbers. Do: tell them yourself
    InvitationNotice {
        /// we are emailing them
        Email = "EMAIL",
        /// no email this time, for example when they had one today. Do: tell them yourself
        NoEmail = "NO_EMAIL",
        /// we do not text phone numbers. Do: tell them yourself
        PhoneOnly = "PHONE_ONLY",
    }
}

/// The invitation you sent, and whether we tell them about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InvitedRider {
    /// The rider. This is the `riderId` in every other call. Null until they accept the invitation.
    pub id: Option<String>,
    /// The invitation. It stays after they accept, so you can match the two. Null for the owner.
    #[serde(rename = "invitationId")]
    pub invitation_id: Option<String>,
    /// Where they are with your company.
    pub status: RiderStatus,
    /// `OWNER`: the company owner, who can ride too. `MEMBER`: everyone else.
    pub role: RiderRole,
    /// Their name on Waysdrop, or the one you invited. Null when you gave none.
    pub name: Option<String>,
    /// Job title in your company. Null for the owner.
    pub title: Option<String>,
    /// The vehicle they ride. Null: none, so they get no jobs.
    #[serde(rename = "vehicleId")]
    pub vehicle_id: Option<String>,
    /// Jobs they have now.
    #[serde(rename = "activeJobIds")]
    pub active_job_ids: Vec<String>,
    /// When we last got a position. Null: not in the last 24 hours, so they get no requests.
    #[serde(rename = "lastSeenAt")]
    pub last_seen_at: Option<String>,
    /// When the invitation ends. Null unless `PENDING`.
    #[serde(rename = "inviteExpiresAt")]
    pub invite_expires_at: Option<String>,
    /// When they were invited or joined.
    #[serde(rename = "createdAt")]
    pub created_at: String,
    /// Whether we tell them. It never tells whether the phone or email has a Waysdrop account.
    pub notice: InvitationNotice,
}

/// What changes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct UpdateRiderRequest {
    /// New job title.
    pub title: String,
}

impl UpdateRiderRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
        }
    }
}

/// Done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RemovedRider {
    /// The rider. Null for a withdrawn invitation.
    pub id: Option<String>,
    /// The invitation, when there was one.
    #[serde(rename = "invitationId")]
    pub invitation_id: Option<String>,
    /// `DETACHED`, or `EXPIRED` for a withdrawn invitation.
    pub status: RiderStatus,
}

/// One rider.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct RiderLocationEntry {
    /// The rider this is about. Required: we never guess it from the key.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// Latitude.
    pub lat: f64,
    /// Longitude.
    pub lon: f64,
    /// How exact it is, in metres, as the phone says. Left out: unknown, and no accuracy is counted in your favour.
    #[serde(rename = "accuracyM", skip_serializing_if = "Option::is_none")]
    pub accuracy_m: Option<f64>,
    /// When the phone measured it. At most 2 minutes ago in a stop call, 60 seconds in `send_rider_locations`, and never in the future. Left out: now.
    #[serde(rename = "capturedAt", skip_serializing_if = "Option::is_none")]
    pub captured_at: Option<String>,
    /// True when the phone says the position is simulated. Always pass it on when you know it. Left out: false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mocked: Option<bool>,
}

impl RiderLocationEntry {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(rider_id: impl Into<String>, lat: f64, lon: f64) -> Self {
        Self {
            rider_id: rider_id.into(),
            lat,
            lon,
            accuracy_m: None,
            captured_at: None,
            mocked: None,
        }
    }

    /// Sets `accuracyM`.
    pub fn accuracy_m(mut self, accuracy_m: f64) -> Self {
        self.accuracy_m = Some(accuracy_m);
        self
    }

    /// Sets `capturedAt`.
    pub fn captured_at(mut self, captured_at: impl Into<String>) -> Self {
        self.captured_at = Some(captured_at.into());
        self
    }

    /// Sets `mocked`.
    pub fn mocked(mut self, mocked: bool) -> Self {
        self.mocked = Some(mocked);
        self
    }
}

/// Many riders in one call.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct RiderLocationsRequest {
    /// 1 to 100 entries, each rider once.
    pub locations: Vec<RiderLocationEntry>,
}

impl RiderLocationsRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(locations: impl IntoIterator<Item = RiderLocationEntry>) -> Self {
        Self {
            locations: locations.into_iter().collect(),
        }
    }
}

open_enum! {
    /// Why it was not saved. `RIDER_NOT_FOUND`: not a rider of yours; stop sending it. `TOO_SOON`: less than half a second after the last one. `TOO_OLD`: `capturedAt` is over 60 seconds old or in the future; check your clock. `PHONE_USED`: the rider's own Waysdrop app sent one in the last 60 seconds, and that counts. `NOT_USED`: we could not trust it. After the last four, send the next one as usual. Null when saved.
    LocationNotSaved {
        /// `RIDER_NOT_FOUND`.
        RiderNotFound = "RIDER_NOT_FOUND",
        /// `TOO_SOON`.
        TooSoon = "TOO_SOON",
        /// `TOO_OLD`.
        TooOld = "TOO_OLD",
        /// `PHONE_USED`.
        PhoneUsed = "PHONE_USED",
        /// `NOT_USED`.
        NotUsed = "NOT_USED",
    }
}

/// One result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RiderLocationResult {
    /// The rider.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// True: this is their position now.
    pub saved: bool,
    /// Why it was not saved. `RIDER_NOT_FOUND`: not a rider of yours; stop sending it. `TOO_SOON`: less than half a second after the last one. `TOO_OLD`: `capturedAt` is over 60 seconds old or in the future; check your clock. `PHONE_USED`: the rider's own Waysdrop app sent one in the last 60 seconds, and that counts. `NOT_USED`: we could not trust it. After the last four, send the next one as usual. Null when saved.
    pub reason: Option<LocationNotSaved>,
}

/// One result per entry, in your order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RiderLocationsResult {
    /// The results.
    pub results: Vec<RiderLocationResult>,
}

/// A kind of vehicle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct VehicleType {
    /// Send it as `typeId`.
    pub id: String,
    /// Its name.
    pub name: String,
}

open_enum! {
    /// Whether the vehicle can work. You set it.
    ///
    /// - `AVAILABLE`: can work. The only one that gets jobs
    /// - `UNAVAILABLE`: not in use
    /// - `IN_REPAIR`: being repaired
    /// - `FAULTY`: broken
    VehicleStatus {
        /// can work. The only one that gets jobs
        Available = "AVAILABLE",
        /// not in use
        Unavailable = "UNAVAILABLE",
        /// being repaired
        InRepair = "IN_REPAIR",
        /// broken
        Faulty = "FAULTY",
    }
}

open_enum! {
    /// Whether Waysdrop allows the vehicle. You can't set it. A vehicle you add is `VERIFIED` at once, and changing it does not alter this.
    ///
    /// - `VERIFIED`: allowed; it can get jobs
    /// - `UNVERIFIED`: Waysdrop staff blocked it. It gets no new jobs until they allow it again. Do: contact support
    VehicleApproval {
        /// allowed; it can get jobs
        Verified = "VERIFIED",
        /// Waysdrop staff blocked it. It gets no new jobs until they allow it again. Do: contact support
        Unverified = "UNVERIFIED",
    }
}

open_enum! {
    /// Which paper.
    PaperKind {
        /// `VEHICLE_INSURANCE`.
        VehicleInsurance = "VEHICLE_INSURANCE",
        /// `VEHICLE_LICENSE`.
        VehicleLicense = "VEHICLE_LICENSE",
        /// `DRIVER_LICENSE`.
        DriverLicense = "DRIVER_LICENSE",
        /// `RIDERS_CARD`.
        RidersCard = "RIDERS_CARD",
        /// `HACKNEY_PERMIT`.
        HackneyPermit = "HACKNEY_PERMIT",
        /// `CMR_PAPER`.
        CmrPaper = "CMR_PAPER",
        /// `NURTW_MEMBERSHIP_CARD`.
        NurtwMembershipCard = "NURTW_MEMBERSHIP_CARD",
    }
}

/// One paper of a vehicle. The file is never shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct VehiclePaper {
    /// Which paper.
    pub paper: PaperKind,
    /// True: we have it.
    #[serde(rename = "onFile")]
    pub on_file: bool,
    /// The date on it. After that date the vehicle can lose jobs that need it. Null when nobody said.
    #[serde(rename = "expiresOn")]
    pub expires_on: Option<String>,
}

/// A vehicle of your company.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Vehicle {
    /// The vehicle.
    pub id: String,
    /// What it is.
    #[serde(rename = "type")]
    pub vehicle_type: VehicleType,
    /// Who rides it. Null: nobody.
    #[serde(rename = "riderId")]
    pub rider_id: Option<String>,
    /// Whether it can work.
    pub status: VehicleStatus,
    /// `VERIFIED` unless Waysdrop staff blocked it.
    pub approval: VehicleApproval,
    /// Number plate. Null when not given.
    #[serde(rename = "registrationNumber")]
    pub registration_number: Option<String>,
    /// Chassis number. Null when not given.
    pub vin: Option<String>,
    /// Maker. Null when not given.
    pub make: Option<String>,
    /// Model. Null when not given.
    pub model: Option<String>,
    /// Year made. Null when not given.
    pub year: Option<String>,
    /// Colour. Null when not given.
    pub colour: Option<String>,
    /// A photo of it.
    #[serde(rename = "imageUrl")]
    pub image_url: String,
    /// Its papers. Empty: none known.
    pub papers: Vec<VehiclePaper>,
    /// When it was added.
    #[serde(rename = "createdAt")]
    pub created_at: String,
    /// The last change.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// The new vehicle.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct AddVehicleRequest {
    /// From `list_vehicle_types`.
    #[serde(rename = "typeId")]
    pub type_id: String,
    /// Number plate.
    #[serde(rename = "registrationNumber", skip_serializing_if = "Option::is_none")]
    pub registration_number: Option<String>,
    /// Chassis number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vin: Option<String>,
    /// Maker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub make: Option<String>,
    /// Model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Year made, 4 digits.
    pub year: String,
    /// Colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// A photo: the `imageUrl` from `upload_vehicle_photo`.
    #[serde(rename = "imageUrl")]
    pub image_url: String,
    /// Whether it can work.
    pub status: VehicleStatus,
}

impl AddVehicleRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(type_id: impl Into<String>, year: impl Into<String>, image_url: impl Into<String>, status: VehicleStatus) -> Self {
        Self {
            type_id: type_id.into(),
            registration_number: None,
            vin: None,
            make: None,
            model: None,
            year: year.into(),
            colour: None,
            image_url: image_url.into(),
            status,
        }
    }

    /// Sets `registrationNumber`.
    pub fn registration_number(mut self, registration_number: impl Into<String>) -> Self {
        self.registration_number = Some(registration_number.into());
        self
    }

    /// Sets `vin`.
    pub fn vin(mut self, vin: impl Into<String>) -> Self {
        self.vin = Some(vin.into());
        self
    }

    /// Sets `make`.
    pub fn make(mut self, make: impl Into<String>) -> Self {
        self.make = Some(make.into());
        self
    }

    /// Sets `model`.
    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Sets `colour`.
    pub fn colour(mut self, colour: impl Into<String>) -> Self {
        self.colour = Some(colour.into());
        self
    }
}

/// Every kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct VehicleTypeList {
    /// All of them, by name. No pages.
    pub items: Vec<VehicleType>,
}

/// One photo.
#[derive(Debug)]
#[non_exhaustive]
pub struct UploadVehiclePhotoRequest {
    /// The photo: JPG, PNG, WebP or AVIF, up to 9 MB.
    pub file: CourierFile,
}

impl UploadVehiclePhotoRequest {
    /// With everything the API requires; the rest is set by the other methods.
    pub fn new(file: CourierFile) -> Self {
        Self {
            file,
        }
    }
}

/// A stored photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct VehiclePhoto {
    /// Send it as `imageUrl`. Anyone with this address can see the photo.
    #[serde(rename = "imageUrl")]
    pub image_url: String,
}

/// Only what changes. A field you leave out stays as it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct UpdateVehicleRequest {
    /// Number plate.
    #[serde(rename = "registrationNumber", skip_serializing_if = "Option::is_none")]
    pub registration_number: Option<String>,
    /// Chassis number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vin: Option<String>,
    /// Maker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub make: Option<String>,
    /// Model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Year made, 4 digits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<String>,
    /// Colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// A photo: the `imageUrl` from `upload_vehicle_photo`.
    #[serde(rename = "imageUrl", skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
    /// Whether it can work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<VehicleStatus>,
    /// Who rides it. Null takes it back from its rider.
    #[serde(rename = "riderId", skip_serializing_if = "Option::is_none")]
    pub rider_id: Option<Option<String>>,
}

impl UpdateVehicleRequest {
    /// With everything the API requires; the rest is set by the other methods.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            registration_number: None,
            vin: None,
            make: None,
            model: None,
            year: None,
            colour: None,
            image_url: None,
            status: None,
            rider_id: None,
        }
    }

    /// Sets `registrationNumber`.
    pub fn registration_number(mut self, registration_number: impl Into<String>) -> Self {
        self.registration_number = Some(registration_number.into());
        self
    }

    /// Sets `vin`.
    pub fn vin(mut self, vin: impl Into<String>) -> Self {
        self.vin = Some(vin.into());
        self
    }

    /// Sets `make`.
    pub fn make(mut self, make: impl Into<String>) -> Self {
        self.make = Some(make.into());
        self
    }

    /// Sets `model`.
    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Sets `year`.
    pub fn year(mut self, year: impl Into<String>) -> Self {
        self.year = Some(year.into());
        self
    }

    /// Sets `colour`.
    pub fn colour(mut self, colour: impl Into<String>) -> Self {
        self.colour = Some(colour.into());
        self
    }

    /// Sets `imageUrl`.
    pub fn image_url(mut self, image_url: impl Into<String>) -> Self {
        self.image_url = Some(image_url.into());
        self
    }

    /// Sets `status`.
    pub fn status(mut self, status: VehicleStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// Sets `riderId`.
    pub fn rider_id(mut self, rider_id: impl Into<String>) -> Self {
        self.rider_id = Some(Some(rider_id.into()));
        self
    }

    /// Sends `riderId: null`, which empties it.
    pub fn clear_rider_id(mut self) -> Self {
        self.rider_id = Some(None);
        self
    }
}

/// Done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RemovedVehicle {
    /// The vehicle.
    pub id: String,
    /// Always true.
    pub removed: bool,
}

/// What `job.requested.offers[]` holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RequestedOffer {
    /// A rider who can take it.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// Answer before this.
    #[serde(rename = "expiresAt")]
    pub expires_at: String,
}

/// `data.object` of `job.requested`: Your riders can take a job.
///
/// Sent when: an offer reaches a rider of the company. One event per company and job, not per rider. It is sent again when a new round of offers starts after the request closed: treat the newest one as current.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobRequestedObject {
    /// `object`.
    pub object: String,
    /// The job. Read it with GET /api/courier/jobs/{id}.
    pub id: String,
    /// `status`.
    pub status: JobStatus,
    /// The riders of the company who can take it now. A newer job.requested for the same job replaces this list.
    pub offers: Vec<RequestedOffer>,
    /// The last of these deadlines.
    #[serde(rename = "expiresAt")]
    pub expires_at: String,
    /// When this happened.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

open_enum! {
    /// TAKEN: another company or rider has it. EXPIRED: nobody answered in time; sent when the next round of offers starts, not at the exact minute. DECLINED: your riders declined. CLOSED: it was cancelled, or changed so that your riders cannot take it.
    CloseReason {
        /// `TAKEN`.
        Taken = "TAKEN",
        /// `EXPIRED`.
        Expired = "EXPIRED",
        /// `DECLINED`.
        Declined = "DECLINED",
        /// `CLOSED`.
        Closed = "CLOSED",
    }
}

/// `data.object` of `job.request_closed`: None of your riders can take the job any more.
///
/// Sent when: the company's last open offer on the job ends without the job becoming its own. A request that simply ran out is announced when the next round of offers starts, not at the exact minute: go by `expiresAt`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobRequestClosedObject {
    /// `object`.
    pub object: String,
    /// The job. Read it with GET /api/courier/jobs/{id}.
    pub id: String,
    /// TAKEN: another company or rider has it. EXPIRED: nobody answered in time; sent when the next round of offers starts, not at the exact minute. DECLINED: your riders declined. CLOSED: it was cancelled, or changed so that your riders cannot take it.
    #[serde(rename = "closeReason")]
    pub close_reason: CloseReason,
    /// When this happened.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// `data.object` of `job.assigned`: A rider of yours has the job.
///
/// Sent when: a rider of the company accepts, or the job moves to another of its riders, through the API or the app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobAssignedObject {
    /// `object`.
    pub object: String,
    /// The job. Read it with GET /api/courier/jobs/{id}.
    pub id: String,
    /// Where the job is now.
    pub status: JobStatus,
    /// The rider who has the job.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// The rider of yours who had it before. Null: it is new to your company.
    #[serde(rename = "previousRiderId")]
    pub previous_rider_id: Option<String>,
    /// When this happened.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

open_enum! {
    /// HANDED_OVER: given to a rider outside your company. OTHER: reserved, nothing sends it today. Handle it, and any reason you don't know, the same way: the job is no longer yours.
    UnassignedReason {
        /// `HANDED_OVER`.
        HandedOver = "HANDED_OVER",
        /// `OTHER`.
        Other = "OTHER",
    }
}

/// `data.object` of `job.unassigned`: The job left your company.
///
/// Sent when: a handover in the app gives the job to a rider outside the company. The reason `OTHER` is reserved, nothing sends it today.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobUnassignedObject {
    /// `object`.
    pub object: String,
    /// The job. Read it with GET /api/courier/jobs/{id}.
    pub id: String,
    /// The rider of yours who had it.
    #[serde(rename = "previousRiderId")]
    pub previous_rider_id: String,
    /// HANDED_OVER: given to a rider outside your company. OTHER: reserved, nothing sends it today. Handle it, and any reason you don't know, the same way: the job is no longer yours.
    pub reason: UnassignedReason,
    /// When this happened.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

open_enum! {
    /// The values of `job.changed.changes[]`.
    JobChange {
        /// `STATUS`.
        Status = "STATUS",
        /// `STOPS`.
        Stops = "STOPS",
        /// `PAY`.
        Pay = "PAY",
        /// `EXPIRES_AT`.
        ExpiresAt = "EXPIRES_AT",
        /// `PAYMENT_MISSED`.
        PaymentMissed = "PAYMENT_MISSED",
        /// `TRIP_PAY_REVIEW`.
        TripPayReview = "TRIP_PAY_REVIEW",
    }
}

/// What `EventStop` holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EventStop {
    /// The stop.
    pub id: String,
    /// What happens there.
    pub kind: StopKind,
    /// Its place in the route. Null when skipped or cancelled.
    pub position: Option<i64>,
    /// Where it is now.
    pub status: StopStatus,
}

/// `data.object` of `job.changed`: The state, stops or pay of your job changed, or a request got more time or opened again.
///
/// Sent when: the job or one of its stops moves to another state, stops are added or removed, the pay changes, the deadline of a request moves, or an accepted request is not paid in time and opens again, or staff decide about the pay of a failed pickup or drop-off. Not for a change that has its own event (assigned, cancelled, completed). A collection sends several events, first with STOPS and then with STATUS: read the job after each. With PAYMENT_MISSED and expiresAt null, none of your riders can take the job now; job.request_closed follows when the request ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobChangedObject {
    /// `object`.
    pub object: String,
    /// The job. Read it with GET /api/courier/jobs/{id}.
    pub id: String,
    /// Where the job is now. ASSIGNING: still a request. A final state comes here only with TRIP_PAY_REVIEW.
    pub status: JobStatus,
    /// The rider who has the job. Null for a request, or while the job rests at a sorting centre, between two riders.
    #[serde(rename = "riderId")]
    pub rider_id: Option<String>,
    /// What changed. For PAY, read the job. PAYMENT_MISSED: you accepted, the customer did not pay in time, and the request is open again. The rider who accepted can't accept it again; another rider of yours can, while the job lists them in offers. A collection sends separate STOPS and STATUS events. TRIP_PAY_REVIEW: staff decided about the pay of a failed pickup or drop-off; read the job. This one can come after the job is over.
    pub changes: Vec<JobChange>,
    /// Answer the request before this. Null for a job.
    #[serde(rename = "expiresAt")]
    pub expires_at: Option<String>,
    /// Every stop, in visiting order.
    pub stops: Vec<EventStop>,
    /// When this happened.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// `data.object` of `job.cancelled`: Your job was cancelled.
///
/// Sent when: the customer or Waysdrop cancels, or a failed pickup leaves nothing to deliver.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobCancelledObject {
    /// `object`.
    pub object: String,
    /// The job. Read it with GET /api/courier/jobs/{id}.
    pub id: String,
    /// `status`.
    pub status: JobStatus,
    /// The rider who had it. Tell them to stop. Null when the job was resting at a sorting centre, between two riders.
    #[serde(rename = "riderId")]
    pub rider_id: Option<String>,
    /// When this happened.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// `data.object` of `job.completed`: Your job is over.
///
/// Sent when: the last stop ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JobCompletedObject {
    /// `object`.
    pub object: String,
    /// The job. Read it with GET /api/courier/jobs/{id}.
    pub id: String,
    /// DELIVERED: everything. PARTIALLY_DELIVERED: some of it. RETURNED: all went back to the sender.
    pub status: JobStatus,
    /// The rider who did it.
    #[serde(rename = "riderId")]
    pub rider_id: String,
    /// Every stop, in visiting order.
    pub stops: Vec<EventStop>,
    /// When this happened.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// `data.object` of `rider.updated`: A rider or an invitation changed.
///
/// Sent when: an invitation is made, answered, withdrawn or runs out; a rider leaves or is removed; or their vehicle changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RiderUpdatedObject {
    /// `object`.
    pub object: String,
    /// The rider's id, or the invitation's while nobody has accepted.
    pub id: String,
    /// The rider, for every other call. Null until they accept.
    #[serde(rename = "riderId")]
    pub rider_id: Option<String>,
    /// The invitation. Null for the owner.
    #[serde(rename = "invitationId")]
    pub invitation_id: Option<String>,
    /// Where they are with the company.
    pub status: RiderStatus,
    /// The vehicle they ride. Null: none.
    #[serde(rename = "vehicleId")]
    pub vehicle_id: Option<String>,
    /// When this happened.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// `data.object` of `vehicle.updated`: A vehicle changed.
///
/// Sent when: a vehicle is added, changed, given to a rider, taken back or removed, or Waysdrop staff block it or allow it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct VehicleUpdatedObject {
    /// `object`.
    pub object: String,
    /// The vehicle.
    pub id: String,
    /// What kind it is.
    #[serde(rename = "typeId")]
    pub type_id: String,
    /// Whether it can work.
    pub status: VehicleStatus,
    /// VERIFIED unless Waysdrop staff blocked it (UNVERIFIED).
    pub approval: VehicleApproval,
    /// Who rides it. Null: nobody.
    #[serde(rename = "riderId")]
    pub rider_id: Option<String>,
    /// True: you removed it.
    pub removed: bool,
    /// When this happened.
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// `data.object` of `ping`: A test event.
///
/// Sent when: the owner sends a test event to an address on the courier website. `livemode` follows the address: true for a live one, false for a test one. No job changed. Answer with any 2xx.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PingObject {
    /// `object`.
    pub object: String,
    /// `id`.
    pub id: String,
    /// `message`.
    pub message: String,
}

/// `data.object` of a webhook. Which variant it is follows the event's `type`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum CourierEventObject {
    /// `job.requested`: Your riders can take a job.
    JobRequested(JobRequestedObject),
    /// `job.request_closed`: None of your riders can take the job any more.
    JobRequestClosed(JobRequestClosedObject),
    /// `job.assigned`: A rider of yours has the job.
    JobAssigned(JobAssignedObject),
    /// `job.unassigned`: The job left your company.
    JobUnassigned(JobUnassignedObject),
    /// `job.changed`: The state, stops or pay of your job changed, or a request got more time or opened again.
    JobChanged(JobChangedObject),
    /// `job.cancelled`: Your job was cancelled.
    JobCancelled(JobCancelledObject),
    /// `job.completed`: Your job is over.
    JobCompleted(JobCompletedObject),
    /// `rider.updated`: A rider or an invitation changed.
    RiderUpdated(RiderUpdatedObject),
    /// `vehicle.updated`: A vehicle changed.
    VehicleUpdated(VehicleUpdatedObject),
    /// `ping`: A test event.
    Ping(PingObject),
    /// An event this version does not know, such as one of a newer API: its object as sent.
    /// Answer 2xx and do nothing with it.
    Unknown(serde_json::Map<String, serde_json::Value>),
}

impl CourierEventObject {
    pub(crate) fn parse(event_type: &str, object: serde_json::Value) -> Result<Self, serde_json::Error> {
        Ok(match event_type {
            "job.requested" => Self::JobRequested(serde_json::from_value(object)?),
            "job.request_closed" => Self::JobRequestClosed(serde_json::from_value(object)?),
            "job.assigned" => Self::JobAssigned(serde_json::from_value(object)?),
            "job.unassigned" => Self::JobUnassigned(serde_json::from_value(object)?),
            "job.changed" => Self::JobChanged(serde_json::from_value(object)?),
            "job.cancelled" => Self::JobCancelled(serde_json::from_value(object)?),
            "job.completed" => Self::JobCompleted(serde_json::from_value(object)?),
            "rider.updated" => Self::RiderUpdated(serde_json::from_value(object)?),
            "vehicle.updated" => Self::VehicleUpdated(serde_json::from_value(object)?),
            "ping" => Self::Ping(serde_json::from_value(object)?),
            _ => Self::Unknown(match object {
                serde_json::Value::Object(map) => map,
                _ => serde_json::Map::new(),
            }),
        })
    }

    /// The id of the job, rider or vehicle the event is about; empty when it has none.
    pub fn id(&self) -> &str {
        match self {
            Self::JobRequested(object) => &object.id,
            Self::JobRequestClosed(object) => &object.id,
            Self::JobAssigned(object) => &object.id,
            Self::JobUnassigned(object) => &object.id,
            Self::JobChanged(object) => &object.id,
            Self::JobCancelled(object) => &object.id,
            Self::JobCompleted(object) => &object.id,
            Self::RiderUpdated(object) => &object.id,
            Self::VehicleUpdated(object) => &object.id,
            Self::Ping(object) => &object.id,
            Self::Unknown(object) => object.get("id").and_then(serde_json::Value::as_str).unwrap_or_default(),
        }
    }
}

/// The ten event types Waysdrop sends a courier company, `ping` included.
pub const COURIER_EVENT_TYPES: [&str; 10] = [
    "job.requested",
    "job.request_closed",
    "job.assigned",
    "job.unassigned",
    "job.changed",
    "job.cancelled",
    "job.completed",
    "rider.updated",
    "vehicle.updated",
    "ping",
];

/// The filters of [`CourierClient::list_job_requests`].
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct ListJobRequestsQuery {
    /// Only for this rider. Left out: all your riders.
    pub rider_id: Option<String>,
    /// How many per page, 1 to 50. Default 20.
    pub limit: Option<i64>,
    /// `page.nextCursor` of the page before. Leave it out for the first page. Keep the other filters the same. Anything we did not give answers `INVALID_CURSOR`.
    pub cursor: Option<String>,
}

impl ListJobRequestsQuery {
    /// With what the call requires; the rest is set by the other methods.
    pub fn new() -> Self {
        Self {
            rider_id: None,
            limit: None,
            cursor: None,
        }
    }

    /// Sets `riderId`.
    pub fn rider_id(mut self, rider_id: impl Into<String>) -> Self {
        self.rider_id = Some(rider_id.into());
        self
    }

    /// Sets `limit`.
    pub fn limit(mut self, limit: i64) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Sets `cursor`.
    pub fn cursor(mut self, cursor: impl Into<String>) -> Self {
        self.cursor = Some(cursor.into());
        self
    }

    fn pairs(self) -> Vec<(&'static str, String)> {
        let mut pairs = vec![];
        if let Some(value) = self.rider_id {
            pairs.push(("riderId", value.to_string()));
        }
        if let Some(value) = self.limit {
            pairs.push(("limit", value.to_string()));
        }
        if let Some(value) = self.cursor {
            pairs.push(("cursor", value.to_string()));
        }
        pairs
    }
}

/// The filters of [`CourierClient::list_jobs`].
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct ListJobsQuery {
    /// `ACTIVE`: running jobs. `PAST`: finished and cancelled ones. Default `ACTIVE`.
    pub state: Option<JobState>,
    /// Only for this rider. Left out: all your riders.
    pub rider_id: Option<String>,
    /// How many per page, 1 to 50. Default 20.
    pub limit: Option<i64>,
    /// `page.nextCursor` of the page before. Leave it out for the first page. Keep the other filters the same. Anything we did not give answers `INVALID_CURSOR`.
    pub cursor: Option<String>,
}

impl ListJobsQuery {
    /// With what the call requires; the rest is set by the other methods.
    pub fn new() -> Self {
        Self {
            state: None,
            rider_id: None,
            limit: None,
            cursor: None,
        }
    }

    /// Sets `state`.
    pub fn state(mut self, state: JobState) -> Self {
        self.state = Some(state);
        self
    }

    /// Sets `riderId`.
    pub fn rider_id(mut self, rider_id: impl Into<String>) -> Self {
        self.rider_id = Some(rider_id.into());
        self
    }

    /// Sets `limit`.
    pub fn limit(mut self, limit: i64) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Sets `cursor`.
    pub fn cursor(mut self, cursor: impl Into<String>) -> Self {
        self.cursor = Some(cursor.into());
        self
    }

    fn pairs(self) -> Vec<(&'static str, String)> {
        let mut pairs = vec![];
        if let Some(value) = self.state {
            pairs.push(("state", value.to_string()));
        }
        if let Some(value) = self.rider_id {
            pairs.push(("riderId", value.to_string()));
        }
        if let Some(value) = self.limit {
            pairs.push(("limit", value.to_string()));
        }
        if let Some(value) = self.cursor {
            pairs.push(("cursor", value.to_string()));
        }
        pairs
    }
}

/// The filters of [`CourierClient::get_pickup_code`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct GetPickupCodeQuery {
    /// The rider who has the job and will show the code.
    pub rider_id: String,
}

impl GetPickupCodeQuery {
    /// With what the call requires; the rest is set by the other methods.
    pub fn new(rider_id: impl Into<String>) -> Self {
        Self {
            rider_id: rider_id.into(),
        }
    }

    fn pairs(self) -> Vec<(&'static str, String)> {
        let pairs = vec![("riderId", self.rider_id.to_string())];
        pairs
    }
}

/// The filters of [`CourierClient::list_riders`].
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct ListRidersQuery {
    /// Only riders with this status. Default `ACTIVE`.
    pub status: Option<RiderStatusFilter>,
    /// How many per page, 1 to 50. Default 20.
    pub limit: Option<i64>,
    /// `page.nextCursor` of the page before. Leave it out for the first page. Keep the other filters the same. Anything we did not give answers `INVALID_CURSOR`.
    pub cursor: Option<String>,
}

impl ListRidersQuery {
    /// With what the call requires; the rest is set by the other methods.
    pub fn new() -> Self {
        Self {
            status: None,
            limit: None,
            cursor: None,
        }
    }

    /// Sets `status`.
    pub fn status(mut self, status: RiderStatusFilter) -> Self {
        self.status = Some(status);
        self
    }

    /// Sets `limit`.
    pub fn limit(mut self, limit: i64) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Sets `cursor`.
    pub fn cursor(mut self, cursor: impl Into<String>) -> Self {
        self.cursor = Some(cursor.into());
        self
    }

    fn pairs(self) -> Vec<(&'static str, String)> {
        let mut pairs = vec![];
        if let Some(value) = self.status {
            pairs.push(("status", value.to_string()));
        }
        if let Some(value) = self.limit {
            pairs.push(("limit", value.to_string()));
        }
        if let Some(value) = self.cursor {
            pairs.push(("cursor", value.to_string()));
        }
        pairs
    }
}

/// The filters of [`CourierClient::list_vehicles`].
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct ListVehiclesQuery {
    /// Only for this rider. Left out: all your riders.
    pub rider_id: Option<String>,
    /// How many per page, 1 to 50. Default 20.
    pub limit: Option<i64>,
    /// `page.nextCursor` of the page before. Leave it out for the first page. Keep the other filters the same. Anything we did not give answers `INVALID_CURSOR`.
    pub cursor: Option<String>,
}

impl ListVehiclesQuery {
    /// With what the call requires; the rest is set by the other methods.
    pub fn new() -> Self {
        Self {
            rider_id: None,
            limit: None,
            cursor: None,
        }
    }

    /// Sets `riderId`.
    pub fn rider_id(mut self, rider_id: impl Into<String>) -> Self {
        self.rider_id = Some(rider_id.into());
        self
    }

    /// Sets `limit`.
    pub fn limit(mut self, limit: i64) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Sets `cursor`.
    pub fn cursor(mut self, cursor: impl Into<String>) -> Self {
        self.cursor = Some(cursor.into());
        self
    }

    fn pairs(self) -> Vec<(&'static str, String)> {
        let mut pairs = vec![];
        if let Some(value) = self.rider_id {
            pairs.push(("riderId", value.to_string()));
        }
        if let Some(value) = self.limit {
            pairs.push(("limit", value.to_string()));
        }
        if let Some(value) = self.cursor {
            pairs.push(("cursor", value.to_string()));
        }
        pairs
    }
}

impl CourierClient {
    /// Check your key.
    ///
    /// Make this call first. It proves the key works and shows your company, what the key may do and the limits in force.
    ///
    /// **Permission:** none; any courier key.
    pub fn get_courier_account(&self) -> CourierCall<CourierAccount> {
        self.call("get_courier_account", Method::GET, route("/me", &[]), Vec::new(), Body::Empty)
    }

    /// Requests your riders can take.
    ///
    /// Jobs waiting for an answer. Each is listed once, with the riders of yours who can take it (`offers`) and when each offer ends.
    ///
    /// Waysdrop chooses who is asked. A rider is asked only when they are `ACTIVE`, ride a vehicle that is `AVAILABLE`, keep job requests switched on in the app, and sent a position in the last 24 hours (`send_rider_locations`). **An empty list usually means one of these is missing.**
    ///
    /// A request leaves the list when it is taken, declined, cancelled or out of time. Use the `job.requested` webhook to hear about new ones at once.
    ///
    /// **Permission:** `jobs:read`.
    ///
    /// **Errors to handle:** `INVALID_CURSOR`, `RIDER_NOT_FOUND`.
    pub fn list_job_requests(&self, query: impl Into<Option<ListJobRequestsQuery>>) -> CourierList<JobRequest> {
        self.list("list_job_requests", route("/jobs/requests", &[]), query.into().map(ListJobRequestsQuery::pairs).unwrap_or_default())
    }

    /// Your jobs.
    ///
    /// Jobs your riders accepted, here or in the app: running ones by default, `state=PAST` for finished and cancelled ones.
    ///
    /// No customer details in lists. Call `get_job` for those.
    ///
    /// **Permission:** `jobs:read`.
    ///
    /// **Errors to handle:** `INVALID_CURSOR`, `RIDER_NOT_FOUND`.
    pub fn list_jobs(&self, query: impl Into<Option<ListJobsQuery>>) -> CourierList<Job> {
        self.list("list_jobs", route("/jobs", &[]), query.into().map(ListJobsQuery::pairs).unwrap_or_default())
    }

    /// One job, with the address and contacts.
    ///
    /// The only call that gives the customer's address and contact, and only while your company has the job. When it is over they are hidden again.
    ///
    /// If the id is a request you have not accepted, `data.object` is `job_request` and there is only the area. The answer is never cached.
    ///
    /// **Permission:** `jobs:read`.
    ///
    /// **Errors to handle:** `JOB_NOT_FOUND`.
    pub fn get_job(&self, job_id: &str) -> CourierCall<JobOrRequest> {
        self.call("get_job", Method::GET, route("/jobs/{}", &[job_id]), Vec::new(), Body::Empty)
    }

    /// Accept a request.
    ///
    /// Takes the job for one rider from the request's `offers`. The first stop is then on the way; you don't need to call anything for that. It also ends that rider's other requests: when none of your other riders can take one, you get `job.request_closed` for it.
    ///
    /// Next: call `get_job` for the address and contacts, and tell the rider. If `status` is `PENDING_PAYMENT`, the customer still has to pay (usually within 20 minutes): don't send the rider yet, and wait for `job.assigned`. If nobody pays in time, the request opens again; the second time, the job is cancelled. The rider who accepted can't accept this job again, not even at a higher price. Another rider of yours can, while `get_job` lists them in `offers`. If it answers `JOB_NOT_FOUND`, none of your riders can.
    ///
    /// **Permission:** `jobs:respond`.
    ///
    /// **Errors to handle:** `ALREADY_ASSIGNED`, `OFFER_NOT_FOUND`, `RIDER_NOT_ELIGIBLE`, `RIDER_NOT_FOUND`.
    pub fn accept_job(&self, job_id: &str, body: AcceptJobRequest) -> CourierWrite<AcceptJobResult> {
        self.write("accept_job", Method::POST, route("/jobs/{}/accept", &[job_id]), Body::json(&body))
    }

    /// Decline a request.
    ///
    /// Ends the offers of the riders you name; your other riders keep theirs. A rider who declined is not asked again unless the price goes up. Declining twice is fine.
    ///
    /// If one of the riders has no offer and never had one, nobody is declined and you get `OFFER_NOT_FOUND`.
    ///
    /// **Permission:** `jobs:respond`.
    ///
    /// **Errors to handle:** `OFFER_NOT_FOUND`, `RIDER_NOT_FOUND`.
    pub fn decline_job(&self, job_id: &str, body: DeclineJobRequest) -> CourierWrite<DeclineJobResult> {
        self.write("decline_job", Method::POST, route("/jobs/{}/decline", &[job_id]), Body::json(&body))
    }

    /// Give the job to another of your riders.
    ///
    /// Only when you change your mind: `accept_job` already chose the first rider. It works while the job is `PACKAGE_ASSIGNED`. After collection the riders hand it over in the app.
    ///
    /// The new rider must be free and able to take the job, with a position from the last 24 hours (`send_rider_locations`), else `RIDER_NOT_ELIGIBLE` with `NO_LOCATION` or `LOCATION_STALE`. The old rider's pickup code stops working at once, so ask for a new one with `get_pickup_code`. The customer is told who comes. Your pay stays the same.
    ///
    /// `JOB_RIDER_CHANGED` names the rider who has the job now in `details.riderId`. When the job changed during your call, `riderId` can be missing: read the job again.
    ///
    /// **Permission:** `jobs:respond`.
    ///
    /// **Errors to handle:** `JOB_ALREADY_COLLECTED`, `JOB_NOT_ACTIVE`, `JOB_NOT_FOUND`, `JOB_RIDER_CHANGED`, `ON_SORTING_ROUTE`, `RIDER_NOT_ELIGIBLE`, `RIDER_NOT_FOUND`, `TRANSFER_IN_PROGRESS`.
    pub fn assign_job(&self, job_id: &str, body: AssignJobRequest) -> CourierWrite<JobProgress> {
        self.write("assign_job", Method::POST, route("/jobs/{}/assign", &[job_id]), Body::json(&body))
    }

    /// The rider is on the way.
    ///
    /// You rarely need this. Waysdrop does it when a job is accepted and when a stop is finished, so the stop in `nextStopId` is normally `EN_ROUTE` already. Calling it then changes nothing and answers normally.
    ///
    /// Use it when the stop's `actions` contain `START`.
    ///
    /// **Permission:** `jobs:run`.
    ///
    /// **Errors to handle:** `ON_SORTING_ROUTE`, `RIDER_NOT_ELIGIBLE`, `RIDER_NOT_FOUND`, `STOP_NOT_FOUND`, `STOP_OUT_OF_ORDER`, `STOP_TRANSITION_CONFLICT`, `TRANSFER_IN_PROGRESS`.
    pub fn start_stop(&self, stop_id: &str, body: StartStopRequest) -> CourierWrite<StopActionResult> {
        self.write("start_stop", Method::POST, route("/stops/{}/on-the-way", &[stop_id]), Body::json(&body))
    }

    /// The rider arrived.
    ///
    /// Send where the rider is now. They must be within 300 metres of the stop. If the phone is unsure, up to 100 metres of `accuracyM` count in their favour. Calling it again when they already arrived is fine.
    ///
    /// Next: at a pickup, `get_pickup_code`. At a drop-off, `complete_stop`.
    ///
    /// **Permission:** `jobs:run`.
    ///
    /// **Errors to handle:** `ON_SORTING_ROUTE`, `RIDER_NOT_ELIGIBLE`, `RIDER_NOT_FOUND`, `STOPS_INVALID_INPUT`, `STOP_NOT_FOUND`, `STOP_OUT_OF_ORDER`, `STOP_TRANSITION_CONFLICT`, `TOO_FAR_FROM_STOP`, `TRANSFER_IN_PROGRESS`.
    pub fn arrive_at_stop(&self, stop_id: &str, body: ArriveAtStopRequest) -> CourierWrite<StopActionResult> {
        self.write("arrive_at_stop", Method::POST, route("/stops/{}/arrive", &[stop_id]), Body::json(&body))
    }

    /// The code the rider shows at a pickup.
    ///
    /// At a pickup the **rider shows** a code, and the person handing over scans or types it on their side. That finishes the pickup. You send nothing: wait for the `job.changed` webhook, or read `list_jobs` every 5 seconds until the stop is `COMPLETED` (one read covers all your running jobs). Don't loop on `get_job`: each read with customer details counts against `jobDetailReadsPerDay`. In a practice job, play `sender_confirms_pickup`.
    ///
    /// Show it on that rider's screen only. Don't store it, log it or send it to the sender. The answer is never cached. The first call may also send the pickup contact their link to confirm.
    ///
    /// A stop that is not a pickup is `STOP_NOT_FOUND`.
    ///
    /// A job on a sorting route has no code here: `QR_NOT_COLLECTABLE` with reason `NOT_READY`. Waiting doesn't change that. `get_job` shows `appOnly: SORTING_ROUTE`, and the rider runs the job in the Waysdrop app.
    ///
    /// **Permission:** `jobs:run`.
    ///
    /// **Errors to handle:** `QR_NOT_COLLECTABLE`, `RIDER_NOT_ELIGIBLE`, `RIDER_NOT_FOUND`, `STOP_NOT_FOUND`.
    pub fn get_pickup_code(&self, stop_id: &str, query: GetPickupCodeQuery) -> CourierCall<PickupCode> {
        self.call("get_pickup_code", Method::GET, route("/stops/{}/pickup-code", &[stop_id]), query.pairs(), Body::Empty)
    }

    /// Upload a photo or signature.
    ///
    /// One image for one stop, as `multipart/form-data`. Then send its `id` in `proofIds` of `complete_stop`, within 24 hours. It works once, for that stop and rider.
    ///
    /// The image is private, and place data inside the file is removed. Up to 5 unused proofs per stop.
    ///
    /// **Permission:** `jobs:run`.
    ///
    /// **Errors to handle:** `PROOF_LIMIT_REACHED`, `RIDER_NOT_ELIGIBLE`, `RIDER_NOT_FOUND`, `STOP_NOT_FOUND`, `UPLOAD_HEIC_UNSUPPORTED`, `UPLOAD_NOT_AN_IMAGE`, `UPLOAD_TOO_LARGE`.
    pub fn upload_proof(&self, body: UploadProofRequest) -> CourierWrite<Proof> {
        self.write("upload_proof", Method::POST, route("/proofs", &[]), Body::form(vec![("riderId", body.rider_id.to_string()), ("stopId", body.stop_id.to_string()), ("kind", body.kind.to_string())], body.file))
    }

    /// Finish a stop.
    ///
    /// **At a drop-off or return:** with `codeRequired: true`, ask the receiver for their 4-digit code and send it in `code`. A photo, signature and the receiver's name can go with it; they never replace the code. With `codeRequired: false`, send no code.
    ///
    /// **At a pickup:** with `codeRequired: true` you don't call this; the sender confirms the rider's code (`get_pickup_code`). Only if nobody there can, send one `PHOTO` proof and `photoFallback`: the pickup goes ahead and Waysdrop staff look at it later. With `codeRequired: false`, call this with just the location.
    ///
    /// The rider must be at the stop, as for `arrive_at_stop`. Wrong codes are counted per stop, here and in the app together: after 5 the stop is locked for a while and the receiver gets a new code. Finishing a finished stop is fine.
    ///
    /// Next: `job.nextStopId`. Null means the job is over.
    ///
    /// **Permission:** `jobs:run`.
    ///
    /// **Errors to handle:** `CODE_INVALID`, `CODE_LOCKED`, `CODE_UNAVAILABLE`, `COLLECTION_CONFIRM_REQUIRED`, `ON_SORTING_ROUTE`, `POD_UNPAID`, `PROOF_NOT_FOUND`, `RIDER_NOT_ELIGIBLE`, `RIDER_NOT_FOUND`, `STOPS_INVALID_INPUT`, `STOP_NOT_FOUND`, `STOP_OUT_OF_ORDER`, `STOP_TRANSITION_CONFLICT`, `TOO_FAR_FROM_STOP`, `TRANSFER_IN_PROGRESS`.
    pub fn complete_stop(&self, stop_id: &str, body: CompleteStopRequest) -> CourierWrite<StopActionResult> {
        self.write("complete_stop", Method::POST, route("/stops/{}/complete", &[stop_id]), Body::json(&body))
    }

    /// The stop could not be done.
    ///
    /// **At a drop-off** the rider must have arrived, still be there and have waited 5 minutes (no wait for `UNSAFE`). The location you send must be under 2 minutes old. `details.refusal` (`StopFailRefusal`) says what is missing.
    ///
    /// **At a pickup** the rider can report it before or after arriving; `RECIPIENT_UNREACHABLE` only after.
    ///
    /// **A last wait of 10 minutes** starts for `RECIPIENT_UNREACHABLE`, and for a pickup where the rider had arrived (except `UNSAFE`). The stop then has `graceEndsAt` (see `get_job`), and stays `ARRIVED`. Until that time it can still be completed; after it, it fails by itself and you get `job.changed`. Reporting it again during the wait is `STOP_TRANSITION_CONFLICT` with `details.graceEndsAt`.
    ///
    /// A failed drop-off adds a `RETURN` stop: take the goods back. A failed pickup skips the drop-offs that needed it, and ends the job (`CANCELLED`) when nothing is left. A return can't fail: contact support.
    ///
    /// **Pay for a failed stop.** The trip can still earn pay: to a failed pickup, and to a failed drop-off and back. If only your API calls said where the rider was, and the rider's own Waysdrop app did not, staff check the trip before we pay it. We can also check other trips to a pickup. While they check, `tripPay` is null and `tripPayReview` is:
    /// ```text
    /// { "status": "UNDER_REVIEW", "amount": { "amountMinor": "50000", "currency": "NGN" } }
    /// ```
    /// You see it in this answer when the stop fails at once, and always on the stop in `get_job`, also after the job is over. You need to do nothing: `job.changed` comes when it is `APPROVED` (paid, and `tripPay` is filled in) or `REJECTED` (not paid). This check is not needed when the rider had the Waysdrop app open at the stop, both on arriving and when it failed.
    ///
    /// A failed drop-off that waits still adds its `RETURN` stop at once: take the goods back as usual. Until staff approve, the job's `pay` leaves out the whole trip to that drop-off and back. A job that ends first is paid without it, and an approval pays it on its own.
    ///
    /// **Permission:** `jobs:run`.
    ///
    /// **Errors to handle:** `ON_SORTING_ROUTE`, `RIDER_NOT_ELIGIBLE`, `RIDER_NOT_FOUND`, `STOPS_INVALID_INPUT`, `STOP_NOT_FOUND`, `STOP_OUT_OF_ORDER`, `STOP_TRANSITION_CONFLICT`, `TOO_FAR_FROM_STOP`, `TRANSFER_IN_PROGRESS`.
    pub fn fail_stop(&self, stop_id: &str, body: FailStopRequest) -> CourierWrite<StopActionResult> {
        self.write("fail_stop", Method::POST, route("/stops/{}/fail", &[stop_id]), Body::json(&body))
    }

    /// Make a practice job.
    ///
    /// Makes a request that the two invented riders can take, and your own practice riders who are ready (see Riders in practice). It rings nobody and moves no money. Next: `list_job_requests`.
    ///
    /// 50 a day. Practice jobs are deleted after 7 days.
    ///
    /// **Permission:** `jobs:respond`.
    ///
    /// **Errors to handle:** `TEST_KEY_REQUIRED`.
    pub fn create_practice_job(&self, body: CreatePracticeJobRequest) -> CourierWrite<JobProgress> {
        self.write("create_practice_job", Method::POST, route("/practice/jobs", &[]), Body::json(&body))
    }

    /// Play the other side.
    ///
    /// Does what a sender, receiver, customer or another courier would do. Then see the answers and webhooks your system gets.
    ///
    /// **Permission:** `jobs:respond`.
    ///
    /// **Errors to handle:** `JOB_NOT_FOUND`, `PRACTICE_EVENT_NOT_POSSIBLE`, `TEST_KEY_REQUIRED`.
    pub fn play_practice_event(&self, job_id: &str, body: PlayPracticeEventRequest) -> CourierWrite<JobProgress> {
        self.write("play_practice_event", Method::POST, route("/practice/jobs/{}/events", &[job_id]), Body::json(&body))
    }

    /// See your practice events.
    ///
    /// The same bodies a webhook address gets, so you can learn them before you have one. They cover practice jobs, riders and vehicles of the last 7 days.
    ///
    /// **Permission:** `jobs:read`.
    ///
    /// **Errors to handle:** `TEST_KEY_REQUIRED`.
    pub fn list_practice_events(&self) -> CourierCall<PracticeEventList> {
        self.call("list_practice_events", Method::GET, route("/practice/events", &[]), Vec::new(), Body::Empty)
    }

    /// Your riders.
    ///
    /// Active riders by default, the owner included. Use `status=PENDING` for open invitations.
    ///
    /// **Permission:** `riders:manage`.
    ///
    /// **Errors to handle:** `INVALID_CURSOR`.
    pub fn list_riders(&self, query: impl Into<Option<ListRidersQuery>>) -> CourierList<Rider> {
        self.list("list_riders", route("/riders", &[]), query.into().map(ListRidersQuery::pairs).unwrap_or_default())
    }

    /// Invite a rider.
    ///
    /// The rider must accept in the Waysdrop app within 7 days. Until then `id` is null and they get no jobs.
    ///
    /// They need a Waysdrop courier profile, a verified identity, the invited phone or email verified, and no vehicle of their own. If they have no account yet, ask them to make one with that phone or email. `rider.updated` tells you their answer: match it by `invitationId`.
    ///
    /// `notice` says whether we tell them. If not, tell them yourself. It never tells whether the phone or email has a Waysdrop account.
    ///
    /// Inviting the same phone or email again replaces the earlier invitation. Riders get the normal rider permissions; only the owner can change those, in Waysdrop.
    ///
    /// **Permission:** `riders:manage`.
    ///
    /// **Errors to handle:** `RIDER_ALREADY_ON_TEAM`, `RIDER_CONTACT_REQUIRED`, `RIDER_IS_OWNER`.
    pub fn invite_rider(&self, body: InviteRiderRequest) -> CourierWrite<InvitedRider> {
        self.write("invite_rider", Method::POST, route("/riders", &[]), Body::json(&body))
    }

    /// One rider.
    ///
    /// By rider id, or by `invitationId`: before they accept you get the open invitation, after it the rider, with their `id`.
    ///
    /// **Permission:** `riders:manage`.
    ///
    /// **Errors to handle:** `RIDER_NOT_FOUND`.
    pub fn get_rider(&self, rider_id: &str) -> CourierCall<Rider> {
        self.call("get_rider", Method::GET, route("/riders/{}", &[rider_id]), Vec::new(), Body::Empty)
    }

    /// Change a rider's job title.
    ///
    /// Only the title can change. Name, phone and photo belong to the rider. To give them a vehicle, use `update_vehicle`. An invitation cannot be changed: send a new one.
    ///
    /// **Permission:** `riders:manage`.
    ///
    /// **Errors to handle:** `RIDER_IS_OWNER`, `RIDER_NOT_FOUND`.
    pub fn update_rider(&self, rider_id: &str, body: UpdateRiderRequest) -> CourierWrite<Rider> {
        self.write("update_rider", Method::PATCH, route("/riders/{}", &[rider_id]), Body::json(&body))
    }

    /// Remove a rider or withdraw an invitation.
    ///
    /// Their vehicle becomes free. Past jobs stay in your lists. To withdraw an invitation, send its `invitationId`.
    ///
    /// **Permission:** `riders:manage`.
    ///
    /// **Errors to handle:** `RIDER_HAS_ACTIVE_JOB`, `RIDER_IS_OWNER`, `RIDER_NOT_FOUND`.
    pub fn remove_rider(&self, rider_id: &str) -> CourierWrite<RemovedRider> {
        self.write("remove_rider", Method::DELETE, route("/riders/{}", &[rider_id]), Body::Empty)
    }

    /// Send your riders' positions.
    ///
    /// Up to 100 riders in one call. Send about every 10 seconds for a rider on a job, and every minute for a free one. Without positions your riders get no requests, so send them even when nobody has a job.
    ///
    /// Each entry is judged alone, so one bad rider does not stop the others. Send what the phone measured and never make a position up.
    ///
    /// The rider's own phone wins: if their Waysdrop app sent a position in the last 60 seconds, yours is not used (`PHONE_USED`). That is normal; keep sending. No `Idempotency-Key` here: sending a position twice does no harm.
    ///
    /// **Permission:** `location:write`.
    pub fn send_rider_locations(&self, body: RiderLocationsRequest) -> CourierCall<RiderLocationsResult> {
        self.call("send_rider_locations", Method::POST, route("/riders/locations", &[]), Vec::new(), Body::json(&body))
    }

    /// Your vehicles.
    ///
    /// Every vehicle of your company, with who rides it.
    ///
    /// **Permission:** `vehicles:manage`.
    ///
    /// **Errors to handle:** `INVALID_CURSOR`, `RIDER_NOT_FOUND`.
    pub fn list_vehicles(&self, query: impl Into<Option<ListVehiclesQuery>>) -> CourierList<Vehicle> {
        self.list("list_vehicles", route("/vehicles", &[]), query.into().map(ListVehiclesQuery::pairs).unwrap_or_default())
    }

    /// Add a vehicle.
    ///
    /// 1. `list_vehicle_types` for the type's id.
    /// 2. `upload_vehicle_photo` for the `imageUrl`.
    /// 3. Call this. The vehicle is ready at once, as in the app.
    /// 4. Give it to a rider with `update_vehicle`. With `status: AVAILABLE` it can get jobs straight away.
    ///
    /// Waysdrop staff can block a vehicle later: `approval` is then `UNVERIFIED`, and it gets no new jobs until they allow it again.
    ///
    /// Papers (insurance, licences) are added in the app for now.
    ///
    /// **Permission:** `vehicles:manage`.
    ///
    /// **Errors to handle:** `VEHICLE_ALREADY_EXISTS`, `VEHICLE_PHOTO_NOT_FOUND`, `VEHICLE_TYPE_NOT_FOUND`.
    pub fn add_vehicle(&self, body: AddVehicleRequest) -> CourierWrite<Vehicle> {
        self.write("add_vehicle", Method::POST, route("/vehicles", &[]), Body::json(&body))
    }

    /// The kinds of vehicle.
    ///
    /// The list seldom changes, so you can keep it for a day.
    ///
    /// **Permission:** `vehicles:manage`.
    pub fn list_vehicle_types(&self) -> CourierCall<VehicleTypeList> {
        self.call("list_vehicle_types", Method::GET, route("/vehicle-types", &[]), Vec::new(), Body::Empty)
    }

    /// Upload a photo of a vehicle.
    ///
    /// One photo, as `multipart/form-data`. Use the answer in `add_vehicle` or `update_vehicle`. This photo is public: no people or papers in it.
    ///
    /// **Permission:** `vehicles:manage`.
    ///
    /// **Errors to handle:** `UPLOAD_HEIC_UNSUPPORTED`, `UPLOAD_NOT_AN_IMAGE`, `UPLOAD_TOO_LARGE`.
    pub fn upload_vehicle_photo(&self, body: UploadVehiclePhotoRequest) -> CourierWrite<VehiclePhoto> {
        self.write("upload_vehicle_photo", Method::POST, route("/vehicle-photos", &[]), Body::form(vec![], body.file))
    }

    /// One vehicle.
    ///
    /// A vehicle of your company.
    ///
    /// **Permission:** `vehicles:manage`.
    ///
    /// **Errors to handle:** `VEHICLE_NOT_FOUND`.
    pub fn get_vehicle(&self, vehicle_id: &str) -> CourierCall<Vehicle> {
        self.call("get_vehicle", Method::GET, route("/vehicles/{}", &[vehicle_id]), Vec::new(), Body::Empty)
    }

    /// Change a vehicle or its rider.
    ///
    /// Send only what changes. `riderId` gives it to a rider, null takes it back. Its rider and status can't change while it is on a job. The type can't change: remove it and add the right one. The change counts at once.
    ///
    /// **Permission:** `vehicles:manage`.
    ///
    /// **Errors to handle:** `RIDER_NOT_ELIGIBLE`, `RIDER_NOT_FOUND`, `VEHICLE_ALREADY_EXISTS`, `VEHICLE_NOT_FOUND`, `VEHICLE_ON_ACTIVE_JOB`, `VEHICLE_PHOTO_NOT_FOUND`.
    pub fn update_vehicle(&self, vehicle_id: &str, body: UpdateVehicleRequest) -> CourierWrite<Vehicle> {
        self.write("update_vehicle", Method::PATCH, route("/vehicles/{}", &[vehicle_id]), Body::json(&body))
    }

    /// Remove a vehicle.
    ///
    /// Its rider gets no more jobs with it. Past jobs stay.
    ///
    /// **Permission:** `vehicles:manage`.
    ///
    /// **Errors to handle:** `VEHICLE_NOT_FOUND`, `VEHICLE_ON_ACTIVE_JOB`.
    pub fn remove_vehicle(&self, vehicle_id: &str) -> CourierWrite<RemovedVehicle> {
        self.write("remove_vehicle", Method::DELETE, route("/vehicles/{}", &[vehicle_id]), Body::Empty)
    }
}
