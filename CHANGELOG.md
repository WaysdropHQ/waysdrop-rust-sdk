# Changelog

## 2.0.0 (API 3.0.0)

- **Breaking:** `DeliveryPackage.size` is removed (the API answers a body carrying `size` with `400 PACKAGE_SIZE_REMOVED`).
- `PackageWeightInput` / `PackageWeightUnit` for the package body's `weight` (required on create) and `DeliveryPackage.weight_detail`.
- `WaysdropError::code()`: the API's machine-readable code from `details.code`.

## 1.1.0

- OAuth module `waysdrop::oauth` — `OAuthClient`, PKCE, token exchange, userinfo

## 1.0.2

- Comprehensive README with full API reference and examples

## 1.0.1

- Fix CI tests by vendoring signature fixture inside the crate

## 1.0.0

- Initial release: Partner API client (18 endpoints) + webhook verify/parse
- Serde-typed response models and `WebhookEnvelope`
- OAuth deferred to v2
