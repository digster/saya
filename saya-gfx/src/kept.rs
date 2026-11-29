//! What a renderer makes once and keeps: its pipelines and bind-group layouts, by name.
//!
//! A pipeline's shape depends only on its shaders, its layouts and its formats, never on the
//! data it later draws. So a renderer that rebuilds a part for new data (a new content pack, a
//! resized world) can take the part's pipelines from here instead of compiling them again: the
//! part asks for each by a name, and the first ask makes it. wgpu's handles are cheap to clone
//! (each is a reference to the one GPU object), so the store hands out clones.
//!
//! A name is the part's own, and a part that makes several variants of one pipeline (one per
//! format, say) names each. Asking for a name with another type is a different entry: the store
//! keys by both, so a mistake makes a second object rather than a wrong one.

use std::any::{Any, TypeId};
use std::borrow::Cow;
use std::collections::HashMap;

/// A kept entry. Natively it's `Send + Sync`, as wgpu's handles are, so a renderer can be built
/// on one thread and drawn from another: the iOS library builds it on a thread with a larger
/// stack than the app's main thread has. On the web wgpu's handles are neither, and a page has
/// one thread anyway. [`Kept::keep`] asks the same of what it keeps, through wgpu's own marker.
#[cfg(not(target_arch = "wasm32"))]
type Item = Box<dyn Any + Send + Sync>;
#[cfg(target_arch = "wasm32")]
type Item = Box<dyn Any>;

/// Pipelines, layouts and anything else cheap to clone that a renderer keeps across rebuilds.
#[derive(Default)]
pub struct Kept {
    items: HashMap<(Cow<'static, str>, TypeId), Item>,
    /// How many entries were made (each ask that found nothing), for a renderer to report and a
    /// test to check that a rebuild compiled nothing new.
    made: usize,
}

impl Kept {
    /// A store with nothing in it yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The entry named `name` of type `T`: the one kept, or `make()`'s, kept from now on.
    pub fn keep<T: Clone + wgpu::WasmNotSendSync + 'static>(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        make: impl FnOnce() -> T,
    ) -> T {
        let key = (name.into(), TypeId::of::<T>());
        if let Some(kept) = self
            .items
            .get(&key)
            .and_then(|item| item.downcast_ref::<T>())
        {
            return kept.clone();
        }
        let made = make();
        self.made += 1;
        self.items.insert(key, Box::new(made.clone()));
        made
    }

    /// The entry named `name` of type `T` made for `version`: the one kept if it was made for the
    /// same version, else `make()`'s, which takes its place. For what a setting reshapes (the
    /// smooth look's plant models, by its crease angle): a slider over the setting keeps one entry,
    /// not one for every value it passes through.
    pub fn keep_for<V, T>(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        version: V,
        make: impl FnOnce() -> T,
    ) -> T
    where
        V: PartialEq + Clone + wgpu::WasmNotSendSync + 'static,
        T: Clone + wgpu::WasmNotSendSync + 'static,
    {
        let key = (name.into(), TypeId::of::<(V, T)>());
        if let Some((kept_version, kept)) = self
            .items
            .get(&key)
            .and_then(|item| item.downcast_ref::<(V, T)>())
            && *kept_version == version
        {
            return kept.clone();
        }
        let made = make();
        self.made += 1;
        self.items.insert(key, Box::new((version, made.clone())));
        made
    }

    /// Whether an entry named `name` of type `T` is kept.
    pub fn has<T: 'static>(&self, name: &str) -> bool {
        self.items
            .contains_key(&(Cow::Owned(name.to_owned()), TypeId::of::<T>()))
    }

    /// How many entries have been made since the store started.
    pub fn made(&self) -> usize {
        self.made
    }

    /// How many entries are kept now.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether nothing is kept yet.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::Kept;

    #[test]
    fn an_entry_made_for_a_version_is_made_again_only_for_another() {
        let mut kept = Kept::new();
        let a: u32 = kept.keep_for("models", 60u64, || 1);
        let same: u32 = kept.keep_for("models", 60u64, || 2);
        let other: u32 = kept.keep_for("models", 45u64, || 3);
        let back: u32 = kept.keep_for("models", 60u64, || 4);
        assert_eq!((a, same, other, back), (1, 1, 3, 4));
        assert_eq!(kept.made(), 3);
        assert_eq!(kept.len(), 1, "one entry, replaced");
    }

    #[test]
    fn makes_each_entry_once_and_hands_out_the_one_kept() {
        let mut kept = Kept::new();
        let mut calls = 0;
        let first: u32 = kept.keep("ground", || {
            calls += 1;
            7
        });
        let again: u32 = kept.keep("ground", || {
            calls += 1;
            9
        });
        assert_eq!((first, again, calls, kept.made()), (7, 7, 1, 1));
        assert!(kept.has::<u32>("ground"));
        assert!(!kept.has::<u64>("ground"), "keyed by type too");
    }

    #[test]
    fn names_and_types_are_separate_entries() {
        let mut kept = Kept::new();
        let a: u32 = kept.keep("a", || 1);
        // An owned name, as a part naming its variants at run time would give.
        let b: u32 = kept.keep(String::from("b"), || 2);
        let a_text: String = kept.keep("a", || "one".to_owned());
        assert_eq!((a, b, a_text.as_str()), (1, 2, "one"));
        assert_eq!((kept.len(), kept.made()), (3, 3));
        assert!(Kept::new().is_empty());
    }
}
