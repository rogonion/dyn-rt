//! Server/provider-face adapters: the ready-made `PathNotebookRegistry`
//! implementation (`ComposedPathNotebookRuntime` — registry + executor +
//! explicit default slot).

pub mod composed;

pub use composed::ComposedPathNotebookRuntime;
