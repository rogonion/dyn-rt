//! Adapters for the jupyter-protocol module, split by subdomain (ADR 0018):
//! `nbformat/` (notebook JSON codec) and later `server/` (wire/HMAC). External
//! crates are imported ONLY here, behind features (ADR 0002/0003).

pub mod nbformat;
