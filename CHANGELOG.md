# Changelog

All notable changes to this package are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

## 0.6.0 — 2026-12-30

- Requires laravel-rust 0.7 (`laravel-rust = "0.7"`). No code changes: the crate uses none of the APIs 0.6 and 0.7 changed, and the Web Push model names its table explicitly (`push_subscriptions`, as PHP's). Applications on laravel-rust 0.5 keep using 0.5.x. Applications follow the [laravel-rust upgrade guide](https://github.com/laravel/rust-framework/blob/v0.7.0/docs/upgrade.md) (sections 0.6.0 and 0.7.0).
- The `fcm` feature uses laravel-firebase 0.6 (`laravel-firebase = "0.6"`), its laravel-rust 0.7 release.

## 0.5.0 — 2026-12-24

- Requires laravel-rust 0.5 (`laravel-rust = "0.5"`). The crate uses none of the APIs 0.5 changed (job dispatch returning `Option`, the removed `retry_on_lost_connection`, the new `locale` fields on `config::app::App`), so there are no code changes. Applications follow the [laravel-rust upgrade guide](https://github.com/laravel/rust-framework/blob/v0.5.0/docs/upgrade.md).
- The `fcm` feature uses laravel-firebase 0.5 (`laravel-firebase = "0.5"`), its laravel-rust 0.5 release.
- Dependencies: tokio 1.55.0, libc 0.2.192, thiserror 2.0.24, uuid 1.30.0 (lockfile).

## 0.4.0 — 2026-12-17

- Requires laravel-rust 0.4 (`laravel-rust = "0.4"`; array choices in validation rules, `load_where` on models, a lowercase `Ulid` type). The crate uses none of the changed APIs, so there are no code changes; see laravel-rust's upgrade guide for the application side. Support laravel-rust 0.4, thanks @MElkmeshi, #5.
- The `fcm` feature uses laravel-firebase 0.4 (`laravel-firebase = "0.4"`), its laravel-rust 0.4 release.

## 0.3.1 — 2026-12-10

- Updated `web-push-native` to 0.6.

## 0.3.0 — 2026-12-09

- Requires laravel-rust 0.3 (`laravel-rust = "0.3"`; unified database API without sqlx). The Web Push subscriptions migration takes `laravel::db::Transaction` (was `AnyTransaction`); the table layout is unchanged. Support laravel-rust 0.3, thanks @MElkmeshi, #2. See laravel-rust's upgrade guide for the application side.
- The `fcm` feature uses laravel-firebase 0.3 (`laravel-firebase = "0.3"`), its laravel-rust 0.3 release.

## 0.2.0 — 2026-12-04

- Requires laravel-rust 0.2 (`laravel-rust = "0.2"`): the provider declares the Web Push migration with `laravel::db::migrations!` at module level, as 0.2 requires. Support laravel-rust 0.2, thanks @MElkmeshi, #1. See laravel-rust's upgrade guide for the application side (sticky connections by default, `first_or_create` / `update_or_create` read from the writer).
- The `fcm` feature uses laravel-firebase 0.2 (`laravel-firebase = "0.2"`).

## 0.1.0 — 2026-12-02

First release, with four channels behind Cargo features:

- `webpush` (laravel-notification-channels/webpush 13.0.1): the `push_subscriptions` table, `HasPushSubscriptions`, `WebPushMessage`, VAPID with `webpush:vapid`, `aes128gcm` encryption, expired subscriptions deleted on 404/410, and the sent/failed events.
- `telegram` (laravel-notification-channels/telegram 8.0.0): `TelegramMessage` with keyboards and chunking, `TelegramFile`, `TelegramLocation`, and the rate limit retry.
- `twilio` (laravel-notification-channels/twilio 4.2.0): text, picture, and call messages, both authentication modes, alphanumeric sender, Messaging Service, debug number, and ignored error codes.
- `fcm` (laravel-notification-channels/fcm 6.2.0): `FcmMessage`, `FcmNotification`, the token and topic channels, through `laravel-firebase`.
