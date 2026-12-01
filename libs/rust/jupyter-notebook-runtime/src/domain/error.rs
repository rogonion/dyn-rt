//! Shared error machinery for the jupyter-notebook-runtime module (ADR
//! 0002/0017/0018): each role (client/server/kernel) owns `#[non_exhaustive]`
//! base error enums built with this macro — mechanical variants plus the
//! `Adapter(Box<dyn Error>)` extension chained via `Error::source()`. No
//! thiserror/anyhow.

macro_rules! port_error {
    ($name:ident, $doc:literal, { $($variant:ident($inner:ty) => $text:literal),* $(,)? }) => {
        #[doc = $doc]
        #[non_exhaustive]
        #[derive(Debug)]
        pub enum $name {
            $(
                #[doc = concat!("`", stringify!($variant), "`.")]
                $variant($inner),
            )*
            /// Adapter-defined failure, boxed; downcast via `Error::source()`.
            Adapter(Box<dyn std::error::Error>),
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                match self {
                    $($name::$variant(inner) => write!(f, concat!($text, ": {}"), inner),)*
                    $name::Adapter(inner) => write!(f, "adapter error: {}", inner),
                }
            }
        }

        impl std::error::Error for $name {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                match self {
                    $name::Adapter(inner) => Some(inner.as_ref()),
                    _ => None,
                }
            }
        }
    };
}

pub(crate) use port_error;
