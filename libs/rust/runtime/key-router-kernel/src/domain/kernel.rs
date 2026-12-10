//! key-router-kernel domain, kernel subdomain (ADR 0018/0019/0023): the op
//! URIs the middleware answers to, the hashable lookup key, and the
//! resolved-directive model. A routed code cell carries a lookup directive:
//!
//! ```toml
//! # fenced as: ```toml dynrt://key-router-kernel/lookup
//! type = "jsonpath"        # optional lookup processor; default "hashmap"
//! key = "$.refs.add"       # ANY hashable reflect value (string, number, bool, …)
//! ```
//!
//! The `key` is resolved against the shared [`crate::application::kernel::KeyRegistry`]
//! using the named [`crate::domain::processor::LookupProcessor`]; the matched
//! entry's [`ResolvedDirective`] is injected into the cell as a new un-stamped
//! fence, and the cell goes back to the `dynrt` router.

use std::hash::{Hash, Hasher};

use dyn_rt_reflect::Reflect;

use crate::error::KeyRouterError;

/// The authority all of this kernel's op URIs live under.
pub const KERNEL_AUTHORITY: &str = "key-router-kernel";

/// The lookup op: `dynrt://key-router-kernel/lookup`.
pub const LOOKUP_URI: &str = "dynrt://key-router-kernel/lookup";

/// The default lookup processor type: exact hashmap full-comparison lookup.
pub const HASHMAP_PROCESSOR: &str = "hashmap";

/// The jsonpath lookup processor type: canonicalized path patterns with
/// lineage/score matching.
pub const JSONPATH_PROCESSOR: &str = "jsonpath";

/// Object-safe key trait: a reflect value that is also natively `Hash + Eq`.
/// `Hash`/`PartialEq` are not dyn-compatible, so the trait carries object-safe
/// `key_hash`/`key_eq` shims (forwarding to the value's own impls) plus
/// `key_clone`.
pub trait ReflectKey: Reflect {
    fn key_hash(&self, state: &mut dyn Hasher);
    fn key_eq(&self, other: &dyn ReflectKey) -> bool;
    fn key_clone(&self) -> Box<dyn ReflectKey>;
}

/// Forwards a `&mut dyn Hasher` as a `Hasher` so a concrete `Hash` impl can be
/// driven through the trait object (identical hash to native `Hash::hash`).
struct HasherShim<'a>(&'a mut dyn Hasher);

impl Hasher for HasherShim<'_> {
    fn finish(&self) -> u64 {
        self.0.finish()
    }

    fn write(&mut self, bytes: &[u8]) {
        self.0.write(bytes)
    }
}

impl<T: Reflect + Hash + Eq + 'static> ReflectKey for T {
    fn key_hash(&self, state: &mut dyn Hasher) {
        Hash::hash(self, &mut HasherShim(state));
    }

    fn key_eq(&self, other: &dyn ReflectKey) -> bool {
        other
            .reflect_as_any()
            .downcast_ref::<T>()
            .is_some_and(|other| self == other)
    }

    fn key_clone(&self) -> Box<dyn ReflectKey> {
        let cloned = self.reflect_clone();
        let concrete = *cloned.reflect_into_any().downcast::<T>().expect("same T");
        Box::new(concrete)
    }
}

/// A hashable lookup key: any reflect value that is also `Hash + Eq` (numbers,
/// booleans, strings, …) — compared and hashed by the VALUE's own native
/// `Hash`/`Eq`, i.e. real hashmap rules (`42 != "42"`, since `i64 != String`).
pub struct LookupKey(pub Box<dyn ReflectKey>);

impl Clone for LookupKey {
    fn clone(&self) -> Self {
        LookupKey(self.0.key_clone())
    }
}

impl std::fmt::Debug for LookupKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LookupKey({})", self.stable_string())
    }
}

impl LookupKey {
    pub fn new(value: impl ReflectKey + 'static) -> Self {
        LookupKey(Box::new(value))
    }

    /// Wraps a parsed (wire) value as a key, normalized to a native scalar.
    /// Only Eq+Hash scalars qualify (bool / i64 / string); floats are rejected
    /// (f64 is not Eq/Hash, so it cannot follow hashmap rules), and so are
    /// sequences/maps/structs. Scalar extraction is variant-exact for the wire
    /// enums (toml::Value & co.), so the order below discriminates correctly;
    /// native i64 also reports f64/string, which is why i64 is checked first.
    pub fn from_reflect(value: Box<dyn Reflect>) -> Result<Self, KeyRouterError> {
        let type_name = value.reflect_type_name();
        if let Some(b) = value.reflect_scalar_bool() {
            return Ok(LookupKey::new(b));
        }
        if let Some(i) = value.reflect_scalar_i64() {
            return Ok(LookupKey::new(i));
        }
        if value.reflect_scalar_f64().is_some() {
            return Err(KeyRouterError::Registry {
                message: format!(
                    "lookup key type '{type_name}' is a float; floats are not Eq/Hash and cannot be hashmap keys"
                ),
            });
        }
        if let Some(s) = value.reflect_scalar_string() {
            return Ok(LookupKey::new(s));
        }
        Err(KeyRouterError::Registry {
            message: format!(
                "lookup key type '{type_name}' is not hashable (only Eq+Hash scalar keys: bool/i64/string)"
            ),
        })
    }

    /// A display form of the key (its stable string rendering) for errors.
    pub fn stable_string(&self) -> String {
        self.0.reflect_stable_string()
    }
}

impl Hash for LookupKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.key_hash(state);
    }
}

impl PartialEq for LookupKey {
    fn eq(&self, other: &Self) -> bool {
        self.0.key_eq(&*other.0)
    }
}

impl Eq for LookupKey {}

/// The directive a registered key points at: injected into the cell (as a new
/// un-stamped fence) when a lookup matches the key. Stored as parts (not a
/// fence string) so injection builds a clean AST node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDirective {
    /// The code-block format token (body content type), e.g. `toml`.
    pub format: String,
    /// The absolute-URI tag of the resolved directive, e.g.
    /// `dynrt://rust-fn-kernel/invoke`.
    pub uri: String,
    /// The fenced body (may be empty for a pure-URI directive).
    pub body: String,
}

impl ResolvedDirective {
    pub fn new(format: &str, uri: &str, body: &str) -> Self {
        ResolvedDirective {
            format: format.to_string(),
            uri: uri.to_string(),
            body: body.to_string(),
        }
    }

    /// The fence info string: `<format> <uri>`.
    pub fn info(&self) -> String {
        format!("{} {}", self.format, self.uri)
    }
}
